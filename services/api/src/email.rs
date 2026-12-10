use anyhow::{anyhow, Context};
use serde_json::Value;
use sqlx::SqlitePool;
use std::time::Duration;
use uuid::Uuid;

const MAX_ATTEMPTS: i32 = 6;

#[derive(Clone)]
struct SmtpSettings {
    enabled: bool,
    recipient_email: String,
    send_time: String,
    smtp_host: String,
    smtp_port: i32,
    smtp_username: String,
    sender_email: String,
    smtp_security: String,
}

struct ClaimedJob {
    id: String,
    job_type: String,
    business_date: String,
    attempt_count: i32,
}

async fn load_settings(db: &SqlitePool) -> anyhow::Result<Option<SmtpSettings>> {
    let row = sqlx::query_as::<_, (bool, String, String, String, i32, String, String, String)>(
        "SELECT enabled,recipient_email,send_time,smtp_host,smtp_port,smtp_username,sender_email,smtp_security \
         FROM email_delivery_settings WHERE singleton_id=1",
    ).fetch_optional(db).await.context("failed to load email settings")?;
    Ok(row.map(|(enabled, recipient_email, send_time, smtp_host, smtp_port, smtp_username, sender_email, smtp_security)| SmtpSettings {
        enabled, recipient_email, send_time, smtp_host, smtp_port, smtp_username, sender_email, smtp_security,
    }))
}

fn smtp_configured(s: &SmtpSettings) -> bool {
    !s.smtp_host.is_empty() && !s.smtp_username.is_empty() && !s.sender_email.is_empty() && !s.recipient_email.is_empty()
}

fn smtp_password() -> Option<String> {
    match std::env::var("FDORA_SMTP_PASSWORD") {
        Ok(v) if !v.trim().is_empty() => Some(v),
        _ => None,
    }
}

/// Colombo business date for the most recent completed send window.
fn target_business_date(settings: &SmtpSettings) -> String {
    // Current Colombo time
    let now_utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let colombo = now_utc + 5 * 3600 + 30 * 60;
    let time_of_day = colombo % 86400;
    let hh = (time_of_day / 3600) as u8;
    let mm = ((time_of_day % 3600) / 60) as u8;

    let parts: Vec<&str> = settings.send_time.splitn(2, ':').collect();
    let send_hh: u8 = parts.first().and_then(|s| s.parse().ok()).unwrap_or(20);
    let send_mm: u8 = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);

    let past_send_time = hh > send_hh || (hh == send_hh && mm >= send_mm);
    let days = if past_send_time { colombo / 86400 } else { colombo / 86400 - 1 };

    let jd = days + 2440588;
    let p = jd + 68569;
    let q = 4 * p / 146097;
    let r = p - (146097 * q + 3) / 4;
    let s = 4000 * (r + 1) / 1461001;
    let t = r - 1461 * s / 4 + 31;
    let month = 80 * t / 2447;
    let day = t - 2447 * month / 80;
    let month2 = month + 2 - 12 * (month / 11);
    let year = 100 * (q - 49) + s + month / 11;
    format!("{year:04}-{month2:02}-{day:02}")
}

async fn recover_stale_leases(db: &SqlitePool) -> anyhow::Result<u64> {
    let result = sqlx::query(
        "UPDATE email_delivery_jobs SET status='pending',locked_at=NULL,next_attempt_at=datetime('now'),updated_at=datetime('now') \
         WHERE status='processing' AND locked_at < datetime('now','-900 seconds')",
    ).execute(db).await.context("failed to recover stale leases")?;
    Ok(result.rows_affected())
}

fn is_month_end(date_str: &str) -> bool {
    let parts: Vec<&str> = date_str.split('-').collect();
    if parts.len() != 3 { return false; }
    let Ok(y) = parts[0].parse::<i32>() else { return false };
    let Ok(m) = parts[1].parse::<u32>() else { return false };
    let Ok(d) = parts[2].parse::<u32>() else { return false };
    let last_day = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0) { 29 } else { 28 },
        _ => return false,
    };
    d == last_day
}

fn job_date_range(job_type: &str, business_date: &str) -> (String, String, &'static str) {
    match job_type {
        "monthly_report" => {
            let from = format!("{}-01", &business_date[..7]);
            (from, business_date.to_string(), "Monthly Report")
        }
        "yearly_report" => {
            let from = format!("{}-01-01", &business_date[..4]);
            (from, business_date.to_string(), "Yearly Report")
        }
        _ => (business_date.to_string(), business_date.to_string(), "Daily Report"),
    }
}

async fn create_due_job(db: &SqlitePool, settings: &SmtpSettings) -> anyhow::Result<bool> {
    let business_date = target_business_date(settings);
    let mut created_any = false;
    let mut types = vec!["daily_report"];
    if is_month_end(&business_date) {
        types.push("monthly_report");
    }
    if business_date.ends_with("-12-31") {
        types.push("yearly_report");
    }
    for jt in types {
        let id = Uuid::new_v4().to_string();
        let result = sqlx::query(
            "INSERT OR IGNORE INTO email_delivery_jobs(id,job_type,business_date,recipient_email) VALUES(?1,?2,?3,?4)",
        ).bind(&id).bind(jt).bind(&business_date).bind(&settings.recipient_email).execute(db).await.context("failed to queue delivery job")?;
        if result.rows_affected() > 0 { created_any = true; }
    }
    Ok(created_any)
}

async fn claim_due_job(db: &SqlitePool) -> anyhow::Result<Option<ClaimedJob>> {
    let result = sqlx::query(
        "UPDATE email_delivery_jobs SET status='processing',locked_at=datetime('now'),attempt_count=attempt_count+1,updated_at=datetime('now') \
         WHERE id=(SELECT id FROM email_delivery_jobs WHERE status IN ('pending','failed') AND next_attempt_at<=datetime('now') ORDER BY next_attempt_at,created_at LIMIT 1)",
    ).execute(db).await.context("failed to claim delivery job")?;
    if result.rows_affected() == 0 { return Ok(None); }
    let job = sqlx::query_as::<_, (String, String, String, i32)>(
        "SELECT id,job_type,business_date,attempt_count FROM email_delivery_jobs WHERE status='processing' AND locked_at>=datetime('now','-5 seconds') ORDER BY locked_at DESC LIMIT 1",
    ).fetch_optional(db).await.context("failed to read claimed job")?;
    Ok(job.map(|(id, job_type, business_date, attempt_count)| ClaimedJob { id, job_type, business_date, attempt_count }))
}

async fn mark_sent(db: &SqlitePool, job_id: &str) -> anyhow::Result<()> {
    sqlx::query("UPDATE email_delivery_jobs SET status='sent',sent_at=datetime('now'),locked_at=NULL,last_error=NULL,next_attempt_at=datetime('now'),updated_at=datetime('now') WHERE id=?1")
        .bind(job_id).execute(db).await.context("failed to mark job sent")?;
    Ok(())
}

fn redact_error(error: &str) -> String {
    let mut text = error.chars().take(400).collect::<String>();
    if let Ok(password) = std::env::var("FDORA_SMTP_PASSWORD") {
        if !password.is_empty() { text = text.replace(&password, "***"); }
    }
    text
}

fn backoff_minutes(attempt: i32) -> i32 {
    2i32.pow((attempt - 1).clamp(1, 6) as u32).min(240)
}

async fn mark_failed(db: &SqlitePool, job_id: &str, attempt: i32, error: &str) -> anyhow::Result<()> {
    let redacted = redact_error(error);
    let backoff = backoff_minutes(attempt);
    sqlx::query(
        "UPDATE email_delivery_jobs SET status='failed',locked_at=NULL,last_error=?2, \
         next_attempt_at=CASE WHEN attempt_count>=?3 THEN datetime('now','+30 days') ELSE datetime('now','+'||?4||' minutes') END, \
         updated_at=datetime('now') WHERE id=?1",
    ).bind(job_id).bind(&redacted).bind(MAX_ATTEMPTS).bind(backoff).execute(db).await.context("failed to mark job failed")?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Attachments
// ---------------------------------------------------------------------------

fn json_str(v: &Value, k: &str) -> String { v.get(k).and_then(|x| x.as_str()).unwrap_or("0").to_string() }
fn json_num(v: &Value, k: &str) -> f64 { v.get(k).and_then(|x| x.as_str()).and_then(|s| s.parse().ok()).or_else(|| v.get(k).and_then(|x| x.as_f64())).unwrap_or(0.0) }
fn json_count(v: &Value, k: &str) -> u32 { v.get(k).and_then(|x| x.as_u64()).unwrap_or(0) as u32 }
fn report_rows(v: &Value, k: &str) -> Vec<Value> { v.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default() }

fn build_xlsx(report: &Value, restaurant_name: &str) -> anyhow::Result<Vec<u8>> {
    use rust_xlsxwriter::{Format, Workbook};
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    let summary = &report["summary"];
    let date = json_str(report, "from");
    let to_date = json_str(report, "to");
    let generated_at = report.get("generated_at").and_then(|x| x.as_str()).unwrap_or("");
    let sheet = wb.add_worksheet();
    sheet.set_name("Summary")?;
    sheet.set_column_width(0, 32)?;
    sheet.set_column_width(1, 28)?;
    sheet.write_with_format(0, 0, format!("{restaurant_name} — Financial Report"), &bold)?;
    sheet.write(1, 0, "Report period")?; sheet.write(1, 1, format!("{date} to {to_date}"))?;
    sheet.write(2, 0, "Generated at (Asia/Colombo)")?; sheet.write(2, 1, generated_at)?;
    let mut row = 4u32;
    for (label, value) in [
        ("Business date", date.clone()),
        ("Cash In / Opening float (LKR)", json_str(summary, "cash_in_opening")),
        ("Sales (LKR)", json_str(summary, "sales")),
        ("Paid bills", json_count(summary, "bill_count").to_string()),
        ("Average bill (LKR)", json_str(summary, "average_bill")),
        ("Recorded expenses (LKR)", json_str(summary, "expenses")),
        ("Sales less expenses (LKR)", json_str(summary, "sales_less_expenses")),
    ] {
        sheet.write_with_format(row, 0, label, &bold)?; sheet.write(row, 1, value.as_str())?; row += 1;
    }
    let sheet = wb.add_worksheet(); sheet.set_name("Cash In & Closing")?;
    for (c, h) in ["Business date","Opened at","Opened by","Opening cash (Cash In)","Cash sales","Cash expenses","Expected","Actual","Variance","Closed by","Closed at"].iter().enumerate() {
        sheet.set_column_width(c as u16, 20)?;
        sheet.write_with_format(0, c as u16, *h, &bold)?;
    }
    for (i, e) in report_rows(report,"cash_sessions").iter().enumerate() {
        let r = i as u32+1;
        sheet.write(r,0,json_str(e,"business_date"))?;
        sheet.write(r,1,e.get("opened_at").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,2,e.get("opened_by").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write_number(r,3,json_num(e,"opening_cash"))?;
        sheet.write_number(r,4,json_num(e,"cash_sales"))?;
        sheet.write_number(r,5,json_num(e,"cash_expenses"))?;
        sheet.write_number(r,6,json_num(e,"expected_closing_cash"))?;
        sheet.write_number(r,7,json_num(e,"actual_closing_cash"))?;
        sheet.write_number(r,8,json_num(e,"variance"))?;
        sheet.write(r,9,e.get("closed_by").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,10,e.get("closed_at").and_then(|x| x.as_str()).unwrap_or(""))?;
    }
    let sheet = wb.add_worksheet(); sheet.set_name("Order Payments")?;
    for (c, h) in ["Bill No.","Order No.","Date","Time","Service Type","Customer","Payment Mode","Items","Subtotal (LKR)","Total Bill (LKR)","Given Money (LKR)","Balance / Change (LKR)","Cashier"].iter().enumerate() {
        sheet.set_column_width(c as u16, if c == 7 { 32 } else { 18 })?;
        sheet.write_with_format(0, c as u16, *h, &bold)?;
    }
    for (i, e) in report_rows(report,"order_payments").iter().enumerate() {
        let r = i as u32+1;
        let paid_at = e.get("paid_at").and_then(|x| x.as_str()).unwrap_or("");
        let mut dt_parts = paid_at.splitn(2, ' ');
        let d_part = dt_parts.next().unwrap_or(paid_at);
        let t_part = dt_parts.next().unwrap_or("");
        sheet.write(r,0,format!("FD-{:04}", json_count(e,"bill_number")))?;
        sheet.write(r,1,format!("#{}", json_count(e,"order_number")))?;
        sheet.write(r,2,d_part)?;
        sheet.write(r,3,t_part)?;
        sheet.write(r,4,if e.get("order_type").and_then(|x| x.as_str()) == Some("dine_in") { "Dine In" } else { "Takeaway" })?;
        sheet.write(r,5,e.get("customer_name").and_then(|x| x.as_str()).unwrap_or("Guest"))?;
        sheet.write(r,6,e.get("payment_method").and_then(|x| x.as_str()).unwrap_or("").to_uppercase())?;
        sheet.write(r,7,e.get("items_summary").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write_number(r,8,json_num(e,"subtotal"))?;
        sheet.write_number(r,9,json_num(e,"total_amount"))?;
        sheet.write_number(r,10,json_num(e,"amount_received"))?;
        sheet.write_number(r,11,json_num(e,"change_given"))?;
        sheet.write(r,12,e.get("cashier_name").and_then(|x| x.as_str()).unwrap_or(""))?;
    }
    let sheet = wb.add_worksheet(); sheet.set_name("Expenses Detail")?;
    for (c, h) in ["Expense #","Date & Time","Category","Description","Method","Amount (LKR)","Status","Receipt Ref","Recorded by","Cancellation reason"].iter().enumerate() {
        sheet.set_column_width(c as u16, if c == 3 { 30 } else { 18 })?;
        sheet.write_with_format(0, c as u16, *h, &bold)?;
    }
    for (i, e) in report_rows(report,"expenses_detail").iter().enumerate() {
        let r = i as u32+1;
        sheet.write_number(r,0,json_count(e,"expense_number") as f64)?;
        sheet.write(r,1,e.get("recorded_at").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,2,e.get("category").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,3,e.get("description").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,4,e.get("method").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write_number(r,5,json_num(e,"amount"))?;
        sheet.write(r,6,e.get("status").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,7,e.get("receipt_reference").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,8,e.get("recorded_by").and_then(|x| x.as_str()).unwrap_or(""))?;
        sheet.write(r,9,e.get("cancellation_reason").and_then(|x| x.as_str()).unwrap_or(""))?;
    }
    let sheet = wb.add_worksheet(); sheet.set_name("Daily Sales")?;
    sheet.set_column_width(0, 16)?; sheet.set_column_width(1, 16)?; sheet.set_column_width(2, 12)?; sheet.set_column_width(3, 16)?;
    sheet.write_with_format(0,0,"Date",&bold)?; sheet.write_with_format(0,1,"Sales (LKR)",&bold)?; sheet.write_with_format(0,2,"Bills",&bold)?; sheet.write_with_format(0,3,"Expenses (LKR)",&bold)?;
    for (i, day) in report_rows(report,"daily").iter().enumerate() { let r = i as u32+1; sheet.write(r,0,json_str(day,"date"))?; sheet.write_number(r,1,json_num(day,"sales"))?; sheet.write_number(r,2,json_count(day,"bills") as f64)?; sheet.write_number(r,3,json_num(day,"expenses"))?; }
    let sheet = wb.add_worksheet(); sheet.set_name("Payments Summary")?;
    sheet.set_column_width(0, 18)?; sheet.set_column_width(1, 18)?; sheet.set_column_width(2, 14)?;
    sheet.write_with_format(0,0,"Method",&bold)?; sheet.write_with_format(0,1,"Amount (LKR)",&bold)?; sheet.write_with_format(0,2,"Transactions",&bold)?;
    for (i, e) in report_rows(report,"payment_breakdown").iter().enumerate() { let r = i as u32+1; sheet.write(r,0,json_str(e,"method"))?; sheet.write_number(r,1,json_num(e,"amount"))?; sheet.write_number(r,2,json_count(e,"transactions") as f64)?; }
    let sheet = wb.add_worksheet(); sheet.set_name("Service Summary")?;
    sheet.set_column_width(0, 18)?; sheet.set_column_width(1, 18)?; sheet.set_column_width(2, 14)?;
    sheet.write_with_format(0,0,"Service",&bold)?; sheet.write_with_format(0,1,"Amount (LKR)",&bold)?; sheet.write_with_format(0,2,"Bills",&bold)?;
    for (i, e) in report_rows(report,"service_breakdown").iter().enumerate() { let r = i as u32+1; sheet.write(r,0,json_str(e,"service"))?; sheet.write_number(r,1,json_num(e,"amount"))?; sheet.write_number(r,2,json_count(e,"bills") as f64)?; }
    let sheet = wb.add_worksheet(); sheet.set_name("Expense Categories")?;
    sheet.set_column_width(0, 22)?; sheet.set_column_width(1, 18)?; sheet.set_column_width(2, 14)?;
    sheet.write_with_format(0,0,"Category",&bold)?; sheet.write_with_format(0,1,"Amount (LKR)",&bold)?; sheet.write_with_format(0,2,"Records",&bold)?;
    for (i, e) in report_rows(report,"expense_breakdown").iter().enumerate() { let r = i as u32+1; sheet.write(r,0,json_str(e,"category"))?; sheet.write_number(r,1,json_num(e,"amount"))?; sheet.write_number(r,2,json_count(e,"records") as f64)?; }
    Ok(wb.save_to_buffer()?.to_vec())
}

fn build_pdf(report: &Value, restaurant_name: &str) -> Option<Vec<u8>> {
    let fonts_dir = if cfg!(windows) { r"C:\Windows\Fonts" } else { "/usr/share/fonts/truetype/liberation" };
    let load = |name: &str| genpdf::fonts::FontData::load(std::path::Path::new(fonts_dir).join(name), None).ok();
    let family = genpdf::fonts::FontFamily {
        regular: load(if cfg!(windows) { "arial.ttf" } else { "LiberationSans-Regular.ttf" })?,
        bold: load(if cfg!(windows) { "arialbd.ttf" } else { "LiberationSans-Bold.ttf" })?,
        italic: load(if cfg!(windows) { "ariali.ttf" } else { "LiberationSans-Italic.ttf" })?,
        bold_italic: load(if cfg!(windows) { "arialbi.ttf" } else { "LiberationSans-BoldItalic.ttf" })?,
    };
    let summary = &report["summary"];
    let mut doc = genpdf::Document::new(family);
    doc.set_title(&format!("{restaurant_name} Daily Report"));
    doc.push(genpdf::elements::Paragraph::new(format!("{restaurant_name}")));
    doc.push(genpdf::elements::Paragraph::new(format!("Daily report - {}", json_str(report, "from"))));
    doc.push(genpdf::elements::Break::new(1));
    for (label, value) in [("Sales (LKR)", json_str(summary,"sales")), ("Paid bills", json_count(summary,"bill_count").to_string()), ("Average bill (LKR)", json_str(summary,"average_bill")), ("Recorded expenses (LKR)", json_str(summary,"expenses")), ("Sales less expenses (LKR)", json_str(summary,"sales_less_expenses"))] {
        doc.push(genpdf::elements::Paragraph::new(format!("{label}: {value}")));
    }
    doc.push(genpdf::elements::Break::new(1));
    for day in report_rows(report, "daily") {
        doc.push(genpdf::elements::Paragraph::new(format!("{} - Rs. {} ({} bills)", json_str(&day,"date"), json_str(&day,"sales"), json_count(&day,"bills"))));
    }
    let mut buf: Vec<u8> = Vec::new();
    doc.render(&mut buf).ok()?;
    Some(buf)
}

fn html_body(report: &Value, restaurant_name: &str) -> String {
    let summary = &report["summary"];
    let escape = |t: &str| t.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;");
    let mut rows = String::new();
    for day in report_rows(report,"daily") { rows.push_str(&format!("<tr><td>{}</td><td align=right>Rs. {}</td><td align=right>{}</td></tr>", escape(&json_str(&day,"date")), escape(&json_str(&day,"sales")), json_count(&day,"bills"))); }
    let mut pays = String::new();
    for e in report_rows(report,"payment_breakdown") { pays.push_str(&format!("<tr><td>{}</td><td align=right>Rs. {}</td><td align=right>{}</td></tr>", escape(&json_str(&e,"method").replace('_'," ")), escape(&json_str(&e,"amount")), json_count(&e,"transactions"))); }
    format!("<html><body style='font-family:Segoe UI,Arial,sans-serif'><h2>{name}</h2><p>Daily report for {date}</p><table cellpadding=6><tr><td><b>Total paid sales</b></td><td>Rs. {sales}</td></tr><tr><td><b>Paid bills</b></td><td>{bills}</td></tr><tr><td><b>Recorded expenses</b></td><td>Rs. {expenses}</td></tr><tr><td><b>Sales less expenses</b></td><td>Rs. {balance}</td></tr></table><h3>Daily sales</h3><table border=1 cellpadding=4>{daily}</table><h3>Payment methods</h3><table border=1 cellpadding=4>{pays}</table><p style='color:#888'>{note}</p></body></html>",
        name=escape(restaurant_name), date=escape(&json_str(report,"from")),
        sales=escape(&json_str(summary,"sales")), bills=json_count(summary,"bill_count"),
        expenses=escape(&json_str(summary,"expenses")), balance=escape(&json_str(summary,"sales_less_expenses")),
        daily=rows, pays=pays, note=escape(&json_str(report,"profit_note")))
}

fn build_transport(s: &SmtpSettings, password: &str) -> anyhow::Result<lettre::AsyncSmtpTransport<lettre::Tokio1Executor>> {
    use lettre::{AsyncSmtpTransport, Tokio1Executor, transport::smtp::authentication::Credentials};
    let creds = Credentials::new(s.smtp_username.clone(), password.to_string());
    let t = if s.smtp_security == "tls" {
        use lettre::transport::smtp::client::{Tls, TlsParameters};
        let params = TlsParameters::new(s.smtp_host.clone()).map_err(|e| anyhow!("TLS error: {e}"))?;
        AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(s.smtp_host.clone()).port(s.smtp_port as u16).tls(Tls::Wrapper(params)).credentials(creds).build()
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&s.smtp_host).map_err(|e| anyhow!("SMTP relay: {e}"))?.port(s.smtp_port as u16).credentials(creds).build()
    };
    Ok(t)
}

fn parse_recipient_mailboxes(raw: &str) -> anyhow::Result<Vec<lettre::message::Mailbox>> {
    let mut out = Vec::new();
    for part in raw.split([',', ';']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mb: lettre::message::Mailbox = trimmed.parse().map_err(|_| anyhow!("invalid recipient email: {trimmed}"))?;
        out.push(mb);
    }
    if out.is_empty() {
        return Err(anyhow!("invalid recipient email"));
    }
    Ok(out)
}

async fn send_report_email(s: &SmtpSettings, password: &str, report: &Value, restaurant_name: &str, label: &str) -> anyhow::Result<()> {
    use lettre::{AsyncTransport, Message, message::{header::ContentType, Attachment, Mailbox, MultiPart}};
    let from: Mailbox = format!("{} <{}>", restaurant_name, s.sender_email).parse().map_err(|_| anyhow!("invalid sender email"))?;
    let recipients = parse_recipient_mailboxes(&s.recipient_email)?;
    let from_date = json_str(report, "from");
    let to_date = json_str(report, "to");
    let period_tag = if from_date == to_date { from_date.clone() } else { format!("{from_date}-to-{to_date}") };
    let html = html_body(report, restaurant_name);
    let plain = format!("{restaurant_name} {label} ({from_date} to {to_date}).\nSales: Rs. {}\nPaid bills: {}\nExpenses: Rs. {}\n", json_str(&report["summary"],"sales"), json_count(&report["summary"],"bill_count"), json_str(&report["summary"],"expenses"));
    let xlsx_bytes = build_xlsx(report, restaurant_name)?;
    let xlsx_ct: ContentType = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".parse().map_err(|_| anyhow!("bad ct"))?;
    let mixed = MultiPart::mixed().singlepart(Attachment::new(format!("fdora-{}-{period_tag}.xlsx", label.to_lowercase().replace(' ', "-"))).body(xlsx_bytes, xlsx_ct));
    let mut builder = Message::builder().from(from).subject(format!("{restaurant_name} - {label} ({period_tag})"));
    for to in recipients {
        builder = builder.to(to);
    }
    let email = builder.multipart(mixed.multipart(MultiPart::alternative_plain_html(plain, html))).map_err(|e| anyhow!("build email: {e}"))?;
    build_transport(s, password)?.send(email).await.map_err(|e| anyhow!("SMTP send failed: {e}"))?;
    Ok(())
}

async fn send_test_email(s: &SmtpSettings, password: &str, restaurant_name: &str) -> anyhow::Result<()> {
    use lettre::{AsyncTransport, Message, message::{Mailbox, SinglePart, header::ContentType}};
    let from: Mailbox = format!("{} <{}>", restaurant_name, s.sender_email).parse().map_err(|_| anyhow!("invalid sender email"))?;
    let recipients = parse_recipient_mailboxes(&s.recipient_email)?;
    let mut builder = Message::builder().from(from).subject(format!("{restaurant_name} - SMTP connection test"));
    for to in recipients {
        builder = builder.to(to);
    }
    let email = builder
        .singlepart(SinglePart::builder().header(ContentType::TEXT_PLAIN).body("This is a test message from F DORA. SMTP is configured correctly.".to_string()))
        .map_err(|e| anyhow!("build email: {e}"))?;
    build_transport(s, password)?.send(email).await.map_err(|e| anyhow!("SMTP send failed: {e}"))?;
    Ok(())
}

async fn restaurant_name(db: &SqlitePool) -> String {
    sqlx::query_scalar("SELECT restaurant_name FROM restaurant_settings WHERE singleton_id=1")
        .fetch_one(db).await.unwrap_or_else(|_| "Foodora Restaurant".to_string())
}

pub async fn test_smtp(db: &SqlitePool) -> anyhow::Result<String> {
    let Some(settings) = load_settings(db).await? else { return Err(anyhow!("email settings not found")); };
    if !smtp_configured(&settings) { return Err(anyhow!("configure SMTP server, username, sender and recipient first")); }
    let Some(password) = smtp_password() else { return Err(anyhow!("the SMTP password is not saved in Windows Credential Manager")); };
    let name = restaurant_name(db).await;
    send_test_email(&settings, &password, &name).await?;
    Ok(format!("A test email was sent to {}.", settings.recipient_email))
}

#[derive(Default, serde::Serialize)]
pub struct DeliverySummary {
    pub stale_recovered: u64,
    pub job_created: bool,
    pub attempted: u32,
    pub sent: u32,
    pub failed: u32,
}

pub async fn run_pass(db: &SqlitePool) -> anyhow::Result<DeliverySummary> {
    let mut summary = DeliverySummary::default();
    summary.stale_recovered = recover_stale_leases(db).await?;
    let Some(settings) = load_settings(db).await? else { return Ok(summary); };
    if !settings.enabled || !smtp_configured(&settings) { return Ok(summary); }
    if create_due_job(db, &settings).await? { summary.job_created = true; }
    while let Some(job) = claim_due_job(db).await? {
        summary.attempted += 1;
        let result = match smtp_password() {
            None => Err(anyhow!("SMTP password not configured")),
            Some(password) => {
                let (from_date, to_date, label) = job_date_range(&job.job_type, &job.business_date);
                let report = crate::report_payload(db, &from_date, &to_date).await
                    .map_err(|_| anyhow!("could not generate report data"))?;
                let name = restaurant_name(db).await;
                send_report_email(&settings, &password, &report, &name, label).await
            }
        };
        match result {
            Ok(()) => { mark_sent(db, &job.id).await?; summary.sent += 1; }
            Err(e) => {
                let msg = format!("{e:#}");
                tracing::warn!(job_id = %job.id, attempt = job.attempt_count, "delivery failed: {msg}");
                mark_failed(db, &job.id, job.attempt_count, &msg).await?;
                summary.failed += 1;
                break;
            }
        }
    }
    Ok(summary)
}

pub async fn run_scheduler(db: SqlitePool) {
    loop {
        if let Err(e) = run_pass(&db).await { tracing::error!("email delivery pass failed: {e:#}"); }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
