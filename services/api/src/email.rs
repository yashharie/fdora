// Scheduled daily-report email delivery.
//
// The queue lives in PostgreSQL (email_delivery_settings / email_delivery_jobs,
// migrations 0008/0009). SMTP credentials are never stored in the database;
// they are read from the FDORA_SMTP_PASSWORD environment variable, which the
// desktop shell fills from Windows Credential Manager.
//
// Two entry points share this code:
//   - the in-process scheduler (spawned by the API server while the desktop
//     app is open), and
//   - the `--email-worker` single-pass CLI mode used by the Windows scheduled
//     task, so delivery still happens while the desktop window is closed.
// Row-level claiming with FOR UPDATE SKIP LOCKED makes concurrent invocations
// safe.

use anyhow::{anyhow, Context};
use serde_json::Value;
use sqlx::PgPool;
use std::time::Duration;
use uuid::Uuid;

const MAX_ATTEMPTS: i32 = 6;
const STALE_LEASE_SECONDS: i64 = 15 * 60;

#[derive(Clone)]
struct SmtpSettings {
    enabled: bool,
    recipient_email: String,
    send_time: String,
    timezone_name: String,
    smtp_host: String,
    smtp_port: i32,
    smtp_username: String,
    sender_email: String,
    smtp_security: String,
}

struct ClaimedJob {
    id: Uuid,
    business_date: String,
    recipient_email: String,
    attempt_count: i32,
}

async fn load_settings(db: &PgPool) -> anyhow::Result<Option<SmtpSettings>> {
    let row = sqlx::query_as::<_, (bool, String, String, String, String, i32, String, String, String)>(
        "SELECT enabled, recipient_email, to_char(send_time, 'HH24:MI') AS send_time, timezone_name, \
         smtp_host, smtp_port, smtp_username, sender_email, smtp_security \
         FROM email_delivery_settings WHERE singleton_id = 1",
    )
    .fetch_optional(db)
    .await
    .context("failed to load email delivery settings")?;
    Ok(row.map(|(enabled, recipient_email, send_time, timezone_name, smtp_host, smtp_port, smtp_username, sender_email, smtp_security)| SmtpSettings {
        enabled, recipient_email, send_time, timezone_name, smtp_host, smtp_port, smtp_username, sender_email, smtp_security,
    }))
}

fn smtp_configured(settings: &SmtpSettings) -> bool {
    !settings.smtp_host.is_empty()
        && !settings.smtp_username.is_empty()
        && !settings.sender_email.is_empty()
        && !settings.recipient_email.is_empty()
}

fn smtp_password() -> Option<String> {
    match std::env::var("FDORA_SMTP_PASSWORD") {
        Ok(value) if !value.trim().is_empty() => Some(value),
        _ => None,
    }
}

/// The most recent business date whose scheduled send time has passed, in the
/// configured reporting timezone. If the local time is before today's send
/// time, the target is yesterday (catch-up for a missed delivery).
async fn target_business_date(db: &PgPool, settings: &SmtpSettings) -> anyhow::Result<String> {
    let date = sqlx::query_scalar::<_, String>(
        "SELECT to_char( \
            (NOW() AT TIME ZONE $1)::date \
            - (CASE WHEN (NOW() AT TIME ZONE $1)::time < $2::time THEN 1 ELSE 0 END), \
            'YYYY-MM-DD')",
    )
    .bind(&settings.timezone_name)
    .bind(&settings.send_time)
    .fetch_one(db)
    .await
    .context("failed to compute the report business date")?;
    Ok(date)
}

async fn recover_stale_leases(db: &PgPool) -> anyhow::Result<u64> {
    let result = sqlx::query(
        "UPDATE email_delivery_jobs \
         SET status='pending', locked_at=NULL, next_attempt_at=NOW(), updated_at=NOW() \
         WHERE status='processing' AND locked_at < NOW() - ($1 * INTERVAL '1 second')",
    )
    .bind(STALE_LEASE_SECONDS)
    .execute(db)
    .await
    .context("failed to recover stale email delivery leases")?;
    Ok(result.rows_affected())
}

/// Idempotently queue today's (or yesterday's, if missed) report job.
async fn create_due_job(db: &PgPool, settings: &SmtpSettings) -> anyhow::Result<bool> {
    let business_date = target_business_date(db, settings).await?;
    let result = sqlx::query(
        "INSERT INTO email_delivery_jobs(job_type, business_date, recipient_email) \
         VALUES ('daily_report', $1::date, $2) \
         ON CONFLICT ON CONSTRAINT email_delivery_one_daily_report DO NOTHING",
    )
    .bind(&business_date)
    .bind(&settings.recipient_email)
    .execute(db)
    .await
    .context("failed to queue the daily report job")?;
    Ok(result.rows_affected() > 0)
}

/// Claim the next due job. Increments the attempt counter and takes a lease.
async fn claim_due_job(db: &PgPool) -> anyhow::Result<Option<ClaimedJob>> {
    let job = sqlx::query_as::<_, (Uuid, String, String, i32)>(
        "UPDATE email_delivery_jobs j \
         SET status='processing', locked_at=NOW(), attempt_count=attempt_count+1, updated_at=NOW() \
         WHERE j.id = ( \
            SELECT id FROM email_delivery_jobs \
            WHERE status IN ('pending','failed') AND next_attempt_at <= NOW() \
            ORDER BY next_attempt_at, created_at \
            LIMIT 1 FOR UPDATE SKIP LOCKED) \
         RETURNING j.id, j.business_date::text AS business_date, j.recipient_email, j.attempt_count",
    )
    .fetch_optional(db)
    .await
    .context("failed to claim an email delivery job")?;
    Ok(job.map(|(id, business_date, recipient_email, attempt_count)| ClaimedJob {
        id, business_date, recipient_email, attempt_count,
    }))
}

async fn mark_sent(db: &PgPool, job_id: Uuid) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE email_delivery_jobs \
         SET status='sent', sent_at=NOW(), locked_at=NULL, last_error=NULL, next_attempt_at=NOW(), updated_at=NOW() \
         WHERE id=$1",
    )
    .bind(job_id)
    .execute(db)
    .await
    .context("failed to mark the delivery job as sent")?;
    Ok(())
}

fn redact_error(error: &str) -> String {
    let mut text = error.chars().take(400).collect::<String>();
    if let Ok(password) = std::env::var("FDORA_SMTP_PASSWORD") {
        if !password.is_empty() {
            text = text.replace(&password, "***");
        }
    }
    text
}

fn backoff_minutes_for_attempt(attempt: i32) -> i32 {
    let exponent = (attempt - 1).clamp(1, 6) as u32;
    2i32.pow(exponent).min(240)
}

async fn mark_failed_with_attempt(db: &PgPool, job_id: Uuid, attempt: i32, error: &str) -> anyhow::Result<()> {
    let redacted = redact_error(error);
    let backoff_minutes = backoff_minutes_for_attempt(attempt);
    sqlx::query(
        "UPDATE email_delivery_jobs \
         SET status='failed', locked_at=NULL, last_error=$2, \
             next_attempt_at = CASE WHEN attempt_count >= $3 \
                 THEN NOW() + INTERVAL '30 days' \
                 ELSE NOW() + ($4 * INTERVAL '1 minute') END, \
             updated_at=NOW() \
         WHERE id=$1",
    )
    .bind(job_id)
    .bind(&redacted)
    .bind(MAX_ATTEMPTS)
    .bind(backoff_minutes as f64)
    .execute(db)
    .await
    .context("failed to record the delivery failure")?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Report attachments
// ---------------------------------------------------------------------------

fn json_str(value: &Value, key: &str) -> String {
    value.get(key).and_then(|v| v.as_str()).unwrap_or("0").to_string()
}

fn json_num(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(|v| v.as_str()).and_then(|s| s.parse().ok())
        .or_else(|| value.get(key).and_then(|v| v.as_f64()))
        .unwrap_or(0.0)
}

fn json_count(value: &Value, key: &str) -> u32 {
    value.get(key).and_then(|v| v.as_u64()).unwrap_or(0) as u32
}

fn report_rows(value: &Value, key: &str) -> Vec<Value> {
    value.get(key).and_then(|v| v.as_array()).cloned().unwrap_or_default()
}

/// Build the native XLSX workbook, mirroring the sheets of the frontend
/// export (Summary, Daily Sales, Payments, Service, Expenses, Cash Closing).
fn build_xlsx(report: &Value, restaurant_name: &str) -> anyhow::Result<Vec<u8>> {
    use rust_xlsxwriter::Workbook;

    let mut workbook = Workbook::new();

    let summary = &report["summary"];
    let title = format!("{restaurant_name} — Daily Report");
    let date = json_str(report, "from");

    let sheet = workbook.add_worksheet();
    sheet.set_name("Summary")?;
    sheet.write(0, 0, title)?;
    let mut row = 2;
    for (label, value) in [
        ("Business date", date.clone()),
        ("Sales (LKR)", json_str(summary, "sales")),
        ("Paid bills", json_count(summary, "bill_count").to_string()),
        ("Average bill (LKR)", json_str(summary, "average_bill")),
        ("Recorded expenses (LKR)", json_str(summary, "expenses")),
        ("Sales less expenses (LKR)", json_str(summary, "sales_less_expenses")),
    ] {
        sheet.write(row, 0, label)?;
        sheet.write(row, 1, value.as_str())?;
        row += 1;
    }

    let sheet = workbook.add_worksheet();
    sheet.set_name("Daily Sales")?;
    sheet.write(0, 0, "Date")?;
    sheet.write(0, 1, "Sales (LKR)")?;
    sheet.write(0, 2, "Bills")?;
    for (index, day) in report_rows(report, "daily").iter().enumerate() {
        sheet.write(index as u32 + 1, 0, json_str(day, "date"))?;
        sheet.write_number(index as u32 + 1, 1, json_num(day, "sales"))?;
        sheet.write_number(index as u32 + 1, 2, json_count(day, "bills") as f64)?;
    }

    let sheet = workbook.add_worksheet();
    sheet.set_name("Payments")?;
    sheet.write(0, 0, "Method")?;
    sheet.write(0, 1, "Amount (LKR)")?;
    sheet.write(0, 2, "Transactions")?;
    for (index, entry) in report_rows(report, "payment_breakdown").iter().enumerate() {
        sheet.write(index as u32 + 1, 0, json_str(entry, "method"))?;
        sheet.write_number(index as u32 + 1, 1, json_num(entry, "amount"))?;
        sheet.write_number(index as u32 + 1, 2, json_count(entry, "transactions") as f64)?;
    }

    let sheet = workbook.add_worksheet();
    sheet.set_name("Service")?;
    sheet.write(0, 0, "Service")?;
    sheet.write(0, 1, "Amount (LKR)")?;
    sheet.write(0, 2, "Bills")?;
    for (index, entry) in report_rows(report, "service_breakdown").iter().enumerate() {
        sheet.write(index as u32 + 1, 0, json_str(entry, "service"))?;
        sheet.write_number(index as u32 + 1, 1, json_num(entry, "amount"))?;
        sheet.write_number(index as u32 + 1, 2, json_count(entry, "bills") as f64)?;
    }

    let sheet = workbook.add_worksheet();
    sheet.set_name("Expenses")?;
    sheet.write(0, 0, "Category")?;
    sheet.write(0, 1, "Amount (LKR)")?;
    sheet.write(0, 2, "Records")?;
    for (index, entry) in report_rows(report, "expense_breakdown").iter().enumerate() {
        sheet.write(index as u32 + 1, 0, json_str(entry, "category"))?;
        sheet.write_number(index as u32 + 1, 1, json_num(entry, "amount"))?;
        sheet.write_number(index as u32 + 1, 2, json_count(entry, "records") as f64)?;
    }

    let sheet = workbook.add_worksheet();
    sheet.set_name("Cash Closing")?;
    for (column, header) in ["Business date", "Opening", "Cash sales", "Cash expenses", "Expected", "Actual", "Variance", "Closed at"].iter().enumerate() {
        sheet.write(0, column as u16, *header)?;
    }
    for (index, entry) in report_rows(report, "cash_sessions").iter().enumerate() {
        let row = index as u32 + 1;
        sheet.write(row, 0, json_str(entry, "business_date"))?;
        sheet.write_number(row, 1, json_num(entry, "opening_cash"))?;
        sheet.write_number(row, 2, json_num(entry, "cash_sales"))?;
        sheet.write_number(row, 3, json_num(entry, "cash_expenses"))?;
        sheet.write_number(row, 4, json_num(entry, "expected_closing_cash"))?;
        sheet.write_number(row, 5, json_num(entry, "actual_closing_cash"))?;
        sheet.write_number(row, 6, json_num(entry, "variance"))?;
        sheet.write(row, 7, json_str(entry, "closed_at"))?;
    }

    let buffer = workbook.save_to_buffer()?;
    Ok(buffer.to_vec())
}

/// Build a simple PDF summary. Uses the standard Arial font files that ship
/// with Windows; if they are unavailable, delivery continues without the
/// PDF attachment.
fn build_pdf(report: &Value, restaurant_name: &str) -> Option<Vec<u8>> {
    let fonts_dir = if cfg!(windows) { r"C:\Windows\Fonts" } else { "/usr/share/fonts/truetype/liberation" };
    let load = |name: &str| -> Option<genpdf::fonts::FontData> {
        genpdf::fonts::FontData::load(std::path::Path::new(fonts_dir).join(name), None).ok()
    };
    let family = genpdf::fonts::FontFamily {
        regular: load(if cfg!(windows) { "arial.ttf" } else { "LiberationSans-Regular.ttf" })?,
        bold: load(if cfg!(windows) { "arialbd.ttf" } else { "LiberationSans-Bold.ttf" })?,
        italic: load(if cfg!(windows) { "ariali.ttf" } else { "LiberationSans-Italic.ttf" })?,
        bold_italic: load(if cfg!(windows) { "arialbi.ttf" } else { "LiberationSans-BoldItalic.ttf" })?,
    };

    let summary = &report["summary"];
    let mut document = genpdf::Document::new(family);
    document.set_title(&format!("{restaurant_name} Daily Report"));
    document.push(genpdf::elements::Paragraph::new(format!("{restaurant_name}")));
    document.push(genpdf::elements::Paragraph::new(format!("Daily report — {}", json_str(report, "from"))));
    document.push(genpdf::elements::Break::new(1));
    for (label, value) in [
        ("Sales (LKR)", json_str(summary, "sales")),
        ("Paid bills", json_count(summary, "bill_count").to_string()),
        ("Average bill (LKR)", json_str(summary, "average_bill")),
        ("Recorded expenses (LKR)", json_str(summary, "expenses")),
        ("Sales less expenses (LKR)", json_str(summary, "sales_less_expenses")),
    ] {
        document.push(genpdf::elements::Paragraph::new(format!("{label}: {value}")));
    }
    document.push(genpdf::elements::Break::new(1));
    for day in report_rows(report, "daily") {
        document.push(genpdf::elements::Paragraph::new(format!(
            "{} — Rs. {} ({} bills)",
            json_str(&day, "date"), json_str(&day, "sales"), json_count(&day, "bills")
        )));
    }
    let mut buffer: Vec<u8> = Vec::new();
    document.render(&mut buffer).ok()?;
    Some(buffer)
}

fn html_body(report: &Value, restaurant_name: &str) -> String {
    let summary = &report["summary"];
    let escape = |text: &str| text
        .replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut rows = String::new();
    for day in report_rows(report, "daily") {
        rows.push_str(&format!(
            "<tr><td>{}</td><td style=\"text-align:right\">Rs. {}</td><td style=\"text-align:right\">{}</td></tr>",
            escape(&json_str(&day, "date")), escape(&json_str(&day, "sales")), json_count(&day, "bills")
        ));
    }
    let mut payments = String::new();
    for entry in report_rows(report, "payment_breakdown") {
        payments.push_str(&format!(
            "<tr><td>{}</td><td style=\"text-align:right\">Rs. {}</td><td style=\"text-align:right\">{}</td></tr>",
            escape(&json_str(&entry, "method").replace('_', " ")), escape(&json_str(&entry, "amount")), json_count(&entry, "transactions")
        ));
    }
    format!(
        "<html><body style=\"font-family:Segoe UI,Arial,sans-serif;color:#181c22\">\
         <h2 style=\"margin-bottom:4px\">{name}</h2>\
         <p style=\"color:#5a6472;margin-top:0\">Daily report for {date} (Asia/Colombo business date)</p>\
         <table cellpadding=\"6\" style=\"border-collapse:collapse\">\
         <tr><td><b>Total paid sales</b></td><td>Rs. {sales}</td></tr>\
         <tr><td><b>Paid bills</b></td><td>{bills}</td></tr>\
         <tr><td><b>Average bill</b></td><td>Rs. {average}</td></tr>\
         <tr><td><b>Recorded expenses</b></td><td>Rs. {expenses}</td></tr>\
         <tr><td><b>Sales less expenses</b></td><td>Rs. {balance}</td></tr>\
         </table>\
         <h3>Daily sales</h3>\
         <table cellpadding=\"6\" style=\"border-collapse:collapse;border:1px solid #d7dbe2\">{daily}</table>\
         <h3>Payment methods</h3>\
         <table cellpadding=\"6\" style=\"border-collapse:collapse;border:1px solid #d7dbe2\">{payments}</table>\
         <p style=\"color:#5a6472;font-size:12px\">{note}</p>\
         <p style=\"color:#5a6472;font-size:12px\">The full report workbook is attached as an Excel (.xlsx) file.</p>\
         </body></html>",
        name = escape(restaurant_name),
        date = escape(&json_str(report, "from")),
        sales = escape(&json_str(summary, "sales")),
        bills = json_count(summary, "bill_count"),
        average = escape(&json_str(summary, "average_bill")),
        expenses = escape(&json_str(summary, "expenses")),
        balance = escape(&json_str(summary, "sales_less_expenses")),
        daily = rows,
        payments = payments,
        note = escape(&json_str(report, "profit_note")),
    )
}

// ---------------------------------------------------------------------------
// SMTP delivery
// ---------------------------------------------------------------------------

fn build_transport(settings: &SmtpSettings, password: &str) -> anyhow::Result<lettre::AsyncSmtpTransport<lettre::Tokio1Executor>> {
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{AsyncSmtpTransport, Tokio1Executor};

    let credentials = Credentials::new(settings.smtp_username.clone(), password.to_string());
    let transport = if settings.smtp_security == "tls" {
        use lettre::transport::smtp::client::{Tls, TlsParameters};
        let parameters = TlsParameters::new(settings.smtp_host.clone())
            .map_err(|error| anyhow!("could not prepare the TLS connection: {error}"))?;
        AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(settings.smtp_host.clone())
            .port(settings.smtp_port as u16)
            .tls(Tls::Wrapper(parameters))
            .credentials(credentials)
            .build()
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::relay(&settings.smtp_host)
            .map_err(|error| anyhow!("could not resolve the SMTP relay: {error}"))?
            .port(settings.smtp_port as u16)
            .credentials(credentials)
            .build()
    };
    Ok(transport)
}

async fn send_report_email(
    settings: &SmtpSettings,
    password: &str,
    report: &Value,
    restaurant_name: &str,
) -> anyhow::Result<()> {
    use lettre::message::{header::ContentType, Attachment, Mailbox, MultiPart};
    use lettre::{AsyncTransport, Message};

    let from: Mailbox = format!("{} <{}>", restaurant_name, settings.sender_email)
        .parse()
        .map_err(|_| anyhow!("the configured sender email is not a valid address"))?;
    let to: Mailbox = settings.recipient_email.clone()
        .parse()
        .map_err(|_| anyhow!("the configured recipient email is not a valid address"))?;

    let date = json_str(report, "from");
    let html = html_body(report, restaurant_name);
    let plain = format!(
        "{restaurant_name} daily report for {date}.\n\nSales: Rs. {}\nPaid bills: {}\nExpenses: Rs. {}\nSales less expenses: Rs. {}\n\nThe full report is attached.",
        json_str(&report["summary"], "sales"),
        json_count(&report["summary"], "bill_count"),
        json_str(&report["summary"], "expenses"),
        json_str(&report["summary"], "sales_less_expenses"),
    );

    let xlsx_content: ContentType = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        .parse()
        .map_err(|_| anyhow!("invalid XLSX content type"))?;
    let xlsx_bytes = build_xlsx(report, restaurant_name)?;
    let mut mixed = MultiPart::mixed().singlepart(
        Attachment::new(format!("fdora-report-{date}.xlsx")).body(xlsx_bytes, xlsx_content),
    );
    if let Some(pdf_bytes) = build_pdf(report, restaurant_name) {
        let pdf_content: ContentType = "application/pdf"
            .parse()
            .map_err(|_| anyhow!("invalid PDF content type"))?;
        mixed = mixed.singlepart(
            Attachment::new(format!("fdora-report-{date}.pdf")).body(pdf_bytes, pdf_content),
        );
    }
    let body = MultiPart::alternative_plain_html(plain, html);
    let full = mixed.multipart(body);

    let email = Message::builder()
        .from(from)
        .to(to)
        .subject(format!("{restaurant_name} — daily report {date}"))
        .multipart(full)
        .map_err(|error| anyhow!("could not build the report message: {error}"))?;

    let transport = build_transport(settings, password)?;
    transport.send(email).await
        .map_err(|error| anyhow!("SMTP delivery failed: {error}"))?;
    Ok(())
}

/// Sends a short test message so the owner can verify the SMTP configuration.
pub async fn test_smtp(db: &PgPool) -> anyhow::Result<String> {
    let Some(settings) = load_settings(db).await? else {
        return Err(anyhow!("email delivery settings were not found"));
    };
    if !smtp_configured(&settings) {
        return Err(anyhow!("configure the SMTP server, username, sender email and recipient first"));
    }
    let Some(password) = smtp_password() else {
        return Err(anyhow!("the SMTP password is not saved in Windows Credential Manager for this user"));
    };
    let restaurant_name = restaurant_name(db).await?;
    send_report_email_with(&settings, &password, &restaurant_name).await?;
    Ok(format!("A test report email was sent to {}.", settings.recipient_email))
}

async fn send_report_email_with(settings: &SmtpSettings, password: &str, restaurant_name: &str) -> anyhow::Result<()> {
    use lettre::message::{Mailbox, SinglePart, header::ContentType};
    use lettre::{AsyncTransport, Message};

    let from: Mailbox = format!("{} <{}>", restaurant_name, settings.sender_email)
        .parse()
        .map_err(|_| anyhow!("the configured sender email is not a valid address"))?;
    let to: Mailbox = settings.recipient_email.clone()
        .parse()
        .map_err(|_| anyhow!("the configured recipient email is not a valid address"))?;
    let email = Message::builder()
        .from(from)
        .to(to)
        .subject(format!("{restaurant_name} — SMTP connection test"))
        .singlepart(
            SinglePart::builder()
                .header(ContentType::TEXT_PLAIN)
                .body("This is a test message from F DORA. If you received it, the report email configuration is working.".to_string()),
        )
        .map_err(|error| anyhow!("could not build the test message: {error}"))?;
    let transport = build_transport(settings, password)?;
    transport.send(email).await
        .map_err(|error| anyhow!("SMTP delivery failed: {error}"))?;
    Ok(())
}

async fn restaurant_name(db: &PgPool) -> anyhow::Result<String> {
    let name: String = sqlx::query_scalar(
        "SELECT restaurant_name FROM restaurant_settings WHERE singleton_id = 1",
    )
    .fetch_one(db)
    .await
    .unwrap_or_else(|_| "F DORA".to_string());
    Ok(name)
}

// ---------------------------------------------------------------------------
// Scheduler
// ---------------------------------------------------------------------------

/// One delivery pass: recover stale leases, queue the due report, then
/// deliver every due job. Safe to run concurrently and repeatedly.
pub async fn run_pass(db: &PgPool) -> anyhow::Result<DeliverySummary> {
    let mut summary = DeliverySummary::default();

    let recovered = recover_stale_leases(db).await?;
    summary.stale_recovered = recovered;

    let Some(settings) = load_settings(db).await? else {
        return Ok(summary);
    };
    if !settings.enabled || !smtp_configured(&settings) {
        return Ok(summary);
    }

    if create_due_job(db, &settings).await? {
        summary.job_created = true;
    }

    while let Some(job) = claim_due_job(db).await? {
        summary.attempted += 1;
        let password = smtp_password();
        let result = match password {
            None => Err(anyhow!("the SMTP password is not configured for this session")),
            Some(password) => {
                let report = crate::report_payload(db, &job.business_date, &job.business_date)
                    .await
                    .map_err(|_| anyhow!("could not generate the report data"))?;
                let restaurant_name = restaurant_name(db).await?;
                send_report_email(&settings, &password, &report, &restaurant_name).await
            }
        };
        match result {
            Ok(()) => {
                mark_sent(db, job.id).await?;
                summary.sent += 1;
            }
            Err(error) => {
                let message = format!("{error:#}");
                tracing::warn!(job_id = %job.id, attempt = job.attempt_count, "daily report delivery failed: {message}");
                mark_failed_with_attempt(db, job.id, job.attempt_count, &message).await?;
                summary.failed += 1;
                // A configuration or authentication problem will not fix
                // itself within this pass; stop after the first failure so
                // we do not hammer the SMTP server.
                break;
            }
        }
    }
    Ok(summary)
}

#[derive(Default, serde::Serialize)]
pub struct DeliverySummary {
    pub stale_recovered: u64,
    pub job_created: bool,
    pub attempted: u32,
    pub sent: u32,
    pub failed: u32,
}

/// Long-running scheduler for the in-process (desktop open) delivery loop.
pub async fn run_scheduler(db: PgPool) {
    loop {
        if let Err(error) = run_pass(&db).await {
            tracing::error!("email delivery pass failed: {error:#}");
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
