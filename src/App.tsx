import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import * as XLSX from "xlsx";
import {
  Activity, BarChart3, Bell, CalendarDays, ChevronDown, CircleDollarSign,
  ClipboardList, Clock3, Coffee, CreditCard, Download, Filter, LayoutDashboard,
  Lock, Moon, Package, Plus, Printer, ReceiptText, Search, Settings, ShoppingBag,
  Sun, TrendingUp, Unlock, Users, Wallet
} from "lucide-react";
import appLogo from "./assets/app-logo.png";
import billLogoBw from "./assets/bill-logo-bw.png";

type AuthUser = { id: string; display_name: string; username: string; role: string };
type AuthResult = { access_token: string; must_change_password: boolean; user: AuthUser };
type SetupCredentials = { username: string; temporary_password: string; recovery_key: string; recovery_email: string; message: string; warning: string };
const API_BASE = "http://127.0.0.1:8787";

const tauriCore = () => (window as unknown as { __TAURI__?: { core?: { invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T> } } }).__TAURI__?.core;

function parseApiDate(value: string): Date {
  if (!value) return new Date();
  const trimmed = value.trim();
  if (/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(trimmed)) {
    return new Date(trimmed.replace(" ", "T") + "Z");
  }
  return new Date(trimmed);
}

function formatColomboDate(value: string): string {
  const d = parseApiDate(value);
  if (Number.isNaN(d.getTime())) return value;
  return d.toLocaleDateString("en-GB", { day: "2-digit", month: "short", year: "numeric", timeZone: "Asia/Colombo" });
}

function formatColomboTime(value: string): string {
  const d = parseApiDate(value);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false, timeZone: "Asia/Colombo" });
}

function formatColomboDateTime(value: string): string {
  const d = parseApiDate(value);
  if (Number.isNaN(d.getTime())) return value;
  return d.toLocaleString("en-LK", { dateStyle: "medium", timeStyle: "short", timeZone: "Asia/Colombo" });
}

function colomboIsoDate(value: string): string {
  const d = parseApiDate(value);
  if (Number.isNaN(d.getTime())) return value.slice(0, 10);
  return d.toLocaleDateString("en-CA", { timeZone: "Asia/Colombo" });
}

function formatMoney(value: string | number): string {
  return Number(value || 0).toLocaleString("en-LK", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

async function apiRequest<T>(path: string, body?: unknown, token?: string, method?: "POST" | "PATCH"): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    method: method ?? (body === undefined ? "GET" : "POST"),
    headers: { "Content-Type": "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
    ...(body === undefined ? {} : { body: JSON.stringify(body) })
  });
  if (!response.ok) {
    if (response.status === 409) {
      throw new Error(
        path.includes("/auth/initialize") ? "F DORA has already been initialized. Please log in."
          : path.includes("/pos/checkout") || path.endsWith("/orders") ? "Open today's cash register with an opening balance before placing orders."
          : path.endsWith("/pay") ? "This order has already been paid or is no longer active."
          : path.includes("/orders/") ? "This order or product is no longer available. Refresh and try again."
          : path.includes("/expense-categories") ? "That expense category already exists. Choose a different name."
          : path.includes("/expenses/") ? "This expense has already been cancelled or changed. Refresh the expense history."
          : path.includes("/expenses") ? "Open today's cash register before recording a cash expense."
          : path.includes("/cash-sessions") ? "A cash register session is already open or closed for today."
          : "That username is already in use. Choose another username."
      );
    }
    if (response.status === 401) throw new Error("The username, password or recovery key is incorrect.");
    if (response.status === 402) throw new Error("The cash received is less than the total bill. Enter the full amount before confirming payment.");
    if (response.status === 403) throw new Error("This account is not allowed to perform this action.");
    if (response.status === 423 || response.status === 429) throw new Error("This account is temporarily locked. Please wait 15 minutes.");
    if (response.status === 412) throw new Error("Configure the SMTP server, username and sender email before enabling daily reports.");
    if (response.status === 503) throw new Error("The local database is not ready. Please restart F DORA.");
    throw new Error(`Request failed (${response.status}). Check that the local F DORA service is running.`);
  }
  return response.json() as Promise<T>;
}

function BrandAvatar({ className }: { className: string }) {
  return <span className={className}><img src={appLogo} alt="Foodora logo" /></span>;
}

function AuthGate({ onAuthenticated }: { onAuthenticated: (token: string, user: AuthUser) => void }) {
  const [screen, setScreen] = useState<"checking" | "unavailable" | "setup" | "credentials" | "login" | "change" | "recover">("checking");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [credentials, setCredentials] = useState<SetupCredentials | null>(null);
  const [pendingToken, setPendingToken] = useState("");
  const [login, setLogin] = useState({ username: "owner", password: "" });
  const [email, setEmail] = useState("");
  const [sendTime, setSendTime] = useState("20:00");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [recovery, setRecovery] = useState({ username: "owner", recovery_key: "" });

  async function checkService() {
    setScreen("checking");
    setError("");
    try {
      const result = await apiRequest<{ initialized: boolean }>("/api/v1/auth/setup-status");
      setScreen(result.initialized ? "login" : "setup");
    } catch (err) {
      const message = err instanceof Error ? err.message : "Unable to connect to F DORA.";
      setError(message === "Failed to fetch"
        ? "The local F DORA service is not running or the database is not ready. Check the installation, then try again."
        : message);
      setScreen("unavailable");
    }
  }

  useEffect(() => { void checkService(); }, []);

  async function submit(event: FormEvent<HTMLFormElement>, action: () => Promise<void>) {
    event.preventDefault(); setBusy(true); setError("");
    try { await action(); } catch (err) { setError(err instanceof Error ? err.message : "Something went wrong."); }
    finally { setBusy(false); }
  }

  async function initialize() {
    const result = await apiRequest<SetupCredentials>("/api/v1/auth/initialize", { recovery_email: email, send_time: sendTime });
    setCredentials(result);
    setScreen("credentials");
  }

  async function signIn() {
    const result = await apiRequest<AuthResult>("/api/v1/auth/login", login);
    if (result.must_change_password) { setPendingToken(result.access_token); setScreen("change"); return; }
    onAuthenticated(result.access_token, result.user);
  }

  async function updatePassword() {
    if (newPassword.length < 12) throw new Error("Use at least 12 characters for your new password.");
    if (newPassword !== confirmPassword) throw new Error("The new passwords do not match.");
    await apiRequest<{ message: string }>("/api/v1/auth/change-password", { current_password: login.password, new_password: newPassword }, pendingToken);
    void tauriCore()?.invoke("clear_auth_token").catch(() => {});
    setLogin(value => ({ ...value, password: newPassword }));
    setNewPassword(""); setConfirmPassword(""); setPendingToken(""); setScreen("login");
    setError("Password changed. Please sign in again with your new password.");
  }

  async function resetPassword() {
    if (newPassword.length < 12) throw new Error("Use at least 12 characters for your new password.");
    if (newPassword !== confirmPassword) throw new Error("The new passwords do not match.");
    await apiRequest<{ message: string }>("/api/v1/auth/recover", { username: recovery.username, recovery_key: recovery.recovery_key, new_password: newPassword });
    void tauriCore()?.invoke("clear_auth_token").catch(() => {});
    setLogin({ username: recovery.username, password: "" }); setNewPassword(""); setConfirmPassword(""); setScreen("login");
    setError("Password reset successfully. Sign in with your new password.");
  }

  const field = (label: string, value: string, onChange: (value: string) => void, type = "text", placeholder = "") => (
    <label className="auth-field"><span>{label}</span><input type={type} value={value} onChange={event => onChange(event.target.value)} placeholder={placeholder} required autoComplete={type === "password" ? "current-password" : "off"} /></label>
  );

  return <div className="auth-screen">
    <section className="auth-card">
      <div className="auth-brand"><BrandAvatar className="auth-brand-icon" /><div><b>FOODORA</b><small>RESTAURANT POS</small></div></div>
      {screen === "checking" ? <div className="auth-message">Connecting to your local restaurant system…</div> : null}
      {screen === "unavailable" ? <>
        <div className="auth-eyebrow">LOCAL SERVICE UNAVAILABLE</div><h1>F DORA is not ready</h1>
        <p className="auth-description">The sign-in service could not connect to the local database. Your Owner account has not been created by this screen yet.</p>
        <div className="auth-alert">{error || "The local F DORA API is unavailable."}</div>
        <button className="auth-submit" disabled={busy} onClick={() => { void checkService(); }}>Retry connection</button>
        <p className="auth-description">If this continues after restarting the computer, the installation may need repair. Do not reinstall or delete the database before backing up your restaurant data.</p>
      </> : null}
      {screen === "setup" ? <>
        <div className="auth-eyebrow">WELCOME TO F DORA</div><h1>Set up your restaurant</h1><p className="auth-description">Create the Owner account for this installation. This is a one-time setup and public registration is disabled.</p>
        <form onSubmit={event => submit(event, initialize)}>
          {field("Owner email (also receives Excel reports)", email, setEmail, "email", "you@example.com")}
          <label className="auth-field"><span>Report email delivery time</span><input type="time" value={sendTime} onChange={event => setSendTime(event.target.value)} required /></label>
          <button className="auth-submit" disabled={busy}>{busy ? "Setting up…" : "Create Owner account"}</button>
        </form>
      </> : null}
      {screen === "credentials" && credentials ? <>
        <div className="auth-eyebrow">SAVE THESE DETAILS</div><h1>Your Owner account is ready</h1><p className="auth-description">{credentials.message}</p>
        <div className="credential-list"><div><small>USERNAME</small><b>{credentials.username}</b></div><div><small>TEMPORARY PASSWORD</small><b>{credentials.temporary_password}</b></div><div><small>OFFLINE RECOVERY KEY</small><b className="recovery-key">{credentials.recovery_key}</b></div><div><small>RECOVERY EMAIL</small><b>{credentials.recovery_email}</b></div></div>
        <p className="auth-warning">{credentials.warning} Keep the recovery key somewhere safe and private. It cannot be displayed again.</p>
        <button className="auth-submit" onClick={() => { setLogin({ username: credentials.username, password: credentials.temporary_password }); setScreen("login"); setCredentials(null); }}>Continue to sign in</button>
      </> : null}
      {screen === "login" ? <>
        <div className="auth-eyebrow">SECURE SIGN IN</div><h1>Welcome back</h1><p className="auth-description">Sign in to your restaurant workspace.</p>
        <form onSubmit={event => submit(event, signIn)}>{field("Username", login.username, value => setLogin(v => ({ ...v, username: value })), "text", "Enter username")}{field("Password", login.password, value => setLogin(v => ({ ...v, password: value })), "password", "Enter password")}<button className="auth-submit" disabled={busy}>{busy ? "Signing in…" : "Sign in"}</button></form>
        <button className="auth-link" onClick={() => { setError(""); setScreen("recover"); }}>Forgot password? Use your offline recovery key</button>
      </> : null}
      {screen === "change" ? <>
        <div className="auth-eyebrow">FIRST SIGN-IN SECURITY</div><h1>Change your password</h1><p className="auth-description">Your temporary password must be replaced before you can use F DORA.</p>
        <form onSubmit={event => submit(event, updatePassword)}>{field("New password (minimum 12 characters)", newPassword, setNewPassword, "password", "Create a strong password")}{field("Confirm new password", confirmPassword, setConfirmPassword, "password", "Enter it again")}<button className="auth-submit" disabled={busy}>{busy ? "Updating…" : "Save new password"}</button></form>
      </> : null}
      {screen === "recover" ? <>
        <div className="auth-eyebrow">OFFLINE ACCOUNT RECOVERY</div><h1>Reset your password</h1><p className="auth-description">Enter the recovery key saved during initial setup. This key can only be used once.</p>
        <form onSubmit={event => submit(event, resetPassword)}>{field("Username", recovery.username, value => setRecovery(v => ({ ...v, username: value })))}{field("Recovery key", recovery.recovery_key, value => setRecovery(v => ({ ...v, recovery_key: value })), "text", "FDORA-…")}{field("New password (minimum 12 characters)", newPassword, setNewPassword, "password")}{field("Confirm new password", confirmPassword, setConfirmPassword, "password")}<button className="auth-submit" disabled={busy}>{busy ? "Resetting…" : "Reset password"}</button></form>
        <button className="auth-link" onClick={() => { setError(""); setScreen("login"); }}>Back to sign in</button>
      </> : null}
      {error ? <div className={error.startsWith("Password") ? "auth-alert success" : "auth-alert"}>{error}</div> : null}
      <div className="auth-footer"><span className="connection-dot" /> Local sign-in · Your credentials stay on this device</div>
    </section>
  </div>;
}

type Section = "Dashboard" | "Point of Sale" | "Bill History" | "Products" | "Expenses" | "Cash Closing" | "Reports" | "Staff & Usage" | "Settings";

const navigation: { label: Section; icon: typeof LayoutDashboard }[] = [
  { label: "Dashboard", icon: LayoutDashboard },
  { label: "Point of Sale", icon: ShoppingBag },
  { label: "Bill History", icon: ReceiptText },
  { label: "Products", icon: Package },
  { label: "Expenses", icon: Wallet },
  { label: "Cash Closing", icon: CircleDollarSign },
  { label: "Reports", icon: TrendingUp },
  { label: "Staff & Usage", icon: Users },
  { label: "Settings", icon: Settings }
];

type BillLine = { product_name: string; quantity: string; unit_price: string; line_total: string };
type PrintableReceipt = {
  bill_number: number;
  order_number: number;
  order_type: string;
  customer_name: string | null;
  paid_at: string;
  cashier_name: string;
  subtotal: string;
  total_amount: string;
  amount_received: string;
  change_given: string;
  payment_method: string;
  restaurant_name: string;
  restaurant_address: string;
  restaurant_phone: string;
  restaurant_email: string;
  receipt_footer: string;
  items: BillLine[];
};

function ReceiptCard({ receipt, onClose, subtitle }: { receipt: PrintableReceipt; onClose?: () => void; subtitle?: string }) {
  const billNo = `FD-${String(receipt.bill_number).padStart(4, "0")}`;
  const serviceLabel = receipt.order_type === "dine_in" ? "Dine In" : "Takeaway";
  const modeLabel = receipt.payment_method.replace(/_/g, " ").toUpperCase();
  const tagline = "GOOD FOOD. GOOD MOOD.";
  const footerText = (receipt.receipt_footer || "THANK YOU, VISIT AGAIN!").trim();

  return (
    <section className="receipt-thermal-wrap">
      <div className="receipt-thermal-card" id="printable-bill">
        <div className="receipt-bw-header">
          <img src={billLogoBw} alt="Billing Logo" className="receipt-bw-logo" />
          <h1>{(receipt.restaurant_name || "FOODORA").toUpperCase()}</h1>
          <div className="receipt-tagline-row">
            <span className="receipt-tagline-line" />
            <span className="receipt-tagline-text">{tagline}</span>
            <span className="receipt-tagline-line" />
          </div>
          {receipt.restaurant_address && <p className="receipt-contact">{receipt.restaurant_address}</p>}
          {receipt.restaurant_email && <p className="receipt-contact">{receipt.restaurant_email}</p>}
        </div>

        <hr className="receipt-dash" />

        <div className="receipt-meta-grid">
          <div><span>Bill No.</span><b>:</b><strong>{billNo}</strong></div>
          <div><span>Order No.</span><b>:</b><strong>#{receipt.order_number}</strong></div>
          <div><span>Date</span><b>:</b><strong>{formatColomboDate(receipt.paid_at)}</strong></div>
          <div><span>Time</span><b>:</b><strong>{formatColomboTime(receipt.paid_at)}</strong></div>
          <div><span>Order Type</span><b>:</b><strong>{serviceLabel}</strong></div>
        </div>

        <hr className="receipt-dash" />

        <table className="receipt-items-table">
          <thead>
            <tr>
              <th>ITEM</th>
              <th>QTY</th>
              <th>UNIT</th>
              <th>TOTAL</th>
            </tr>
          </thead>
          <tbody>
            {receipt.items.map((item, idx) => (
              <tr key={`${item.product_name}-${idx}`}>
                <td>{idx + 1}. {item.product_name}</td>
                <td>{item.quantity}</td>
                <td>Rs. {formatMoney(item.unit_price)}</td>
                <td><strong>Rs. {formatMoney(item.line_total)}</strong></td>
              </tr>
            ))}
          </tbody>
        </table>

        <hr className="receipt-dash" />

        <div className="receipt-totals-block">
          <div className="receipt-subtotal-row">
            <span>SUBTOTAL</span>
            <span>Rs. {formatMoney(receipt.subtotal)}</span>
          </div>
          <div className="receipt-grand-total">
            <span>GRAND TOTAL</span>
            <strong>Rs. {formatMoney(receipt.total_amount)}</strong>
          </div>
        </div>

        <hr className="receipt-dash" />

        <div className="receipt-payment-status">
          <div><span>Payment Status</span><strong>PAID</strong></div>
          <div><span>Payment Mode</span><strong>{modeLabel}</strong></div>
          {receipt.payment_method === "cash" && (
            <>
              <div><span>Cash Received</span><span>Rs. {formatMoney(receipt.amount_received)}</span></div>
              <div><span>Change Given</span><span>Rs. {formatMoney(receipt.change_given)}</span></div>
            </>
          )}
        </div>

        <div className="receipt-bw-footer">
          <div className="receipt-star-divider"><span /><i>★</i><span /></div>
          <p className="receipt-thanks-bold">{footerText}</p>
          {receipt.restaurant_phone && (
            <p className="receipt-preorder-phone">For Orders &amp; Pre-Orders, Call: {receipt.restaurant_phone}</p>
          )}
          {subtitle && <small className="receipt-audit-note">{subtitle}</small>}
        </div>
      </div>

      <div className="receipt-print-actions">
        <button className="primary-button" onClick={() => window.print()}><Printer size={15} /> Print Bill (B&W)</button>
        {onClose && <button className="filter-button" onClick={onClose}>Close Bill</button>}
      </div>
    </section>
  );
}

type StaffUser = { id: string; display_name: string; username: string; role: "owner" | "cashier" | "waiter"; is_active: boolean; created_at: string; last_login_at: string | null };
type AdminOverview = { total_users: number; active_users: number; disabled_users: number; owner_count: number; cashier_count: number; waiter_count: number; installation_id: string; registry_enabled: boolean; registered_at: string | null };
type StaffCredentials = { id: string; display_name: string; username: string; role: string; temporary_password: string; must_change_password: boolean; message: string };
type AuditEntry = { id: number; actor_name: string | null; action: string; entity_type: string; entity_id: string | null; details: string; created_at: string };

function StaffManagement({ token }: { token: string }) {
  const [users, setUsers] = useState<StaffUser[]>([]);
  const [overview, setOverview] = useState<AdminOverview | null>(null);
  const [audit, setAudit] = useState<AuditEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [search, setSearch] = useState("");
  const [roleFilter, setRoleFilter] = useState("all");
  const [statusFilter, setStatusFilter] = useState("all");
  const [auditSearch, setAuditSearch] = useState("");
  const [showCreate, setShowCreate] = useState(false);
  const [editing, setEditing] = useState<StaffUser | null>(null);
  const [createdCredentials, setCreatedCredentials] = useState<StaffCredentials | null>(null);
  const [form, setForm] = useState({ display_name: "", username: "", role: "cashier" });
  const [editForm, setEditForm] = useState({ display_name: "", role: "cashier" });

  async function refresh() {
    setLoading(true); setError("");
    try {
      const [nextOverview, nextUsers, nextAudit] = await Promise.all([
        apiRequest<AdminOverview>("/api/v1/admin/overview", undefined, token),
        apiRequest<StaffUser[]>("/api/v1/admin/users", undefined, token),
        apiRequest<AuditEntry[]>("/api/v1/admin/audit-logs", undefined, token)
      ]);
      setOverview(nextOverview); setUsers(nextUsers); setAudit(nextAudit);
    } catch (err) { setError(err instanceof Error ? err.message : "Unable to load staff administration."); }
    finally { setLoading(false); }
  }

  useEffect(() => { void refresh(); }, [token]);

  async function runAction(action: () => Promise<void>) {
    setBusy(true); setError(""); setNotice("");
    try { await action(); }
    catch (err) { setError(err instanceof Error ? err.message : "The operation could not be completed."); }
    finally { setBusy(false); }
  }

  async function createStaff(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    await runAction(async () => {
      const result = await apiRequest<StaffCredentials>("/api/v1/admin/users", form, token);
      setCreatedCredentials(result); setShowCreate(false); setForm({ display_name: "", username: "", role: "cashier" });
      setNotice("Staff account created. Save the temporary password before closing this message.");
      await refresh();
    });
  }

  async function saveEdit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); if (!editing) return;
    await runAction(async () => {
      await apiRequest<{ message: string }>(`/api/v1/admin/users/${editing.id}`, editForm, token, "PATCH");
      setEditing(null); setNotice("Staff account updated."); await refresh();
    });
  }

  async function toggleActive(user: StaffUser) {
    const action = user.is_active ? "disable" : "reactivate";
    if (!window.confirm(`Are you sure you want to ${action} ${user.display_name}? ${user.is_active ? "Their active sessions will be revoked." : "They will be able to sign in again."}`)) return;
    await runAction(async () => {
      await apiRequest<{ message: string }>(`/api/v1/admin/users/${user.id}`, { is_active: !user.is_active }, token, "PATCH");
      setNotice(`Account ${user.is_active ? "disabled" : "reactivated"}.`); await refresh();
    });
  }

  async function resetPassword(user: StaffUser) {
    if (!window.confirm(`Generate a new temporary password for ${user.display_name}? Their current sessions will be revoked.`)) return;
    await runAction(async () => {
      const result = await apiRequest<StaffCredentials>(`/api/v1/admin/users/${user.id}/reset-password`, {}, token);
      setCreatedCredentials(result); setNotice("A new temporary password was generated. Share it securely."); await refresh();
    });
  }

  const filtered = users.filter(user => {
    const matchText = `${user.display_name} ${user.username} ${user.role}`.toLowerCase().includes(search.toLowerCase());
    const matchRole = roleFilter === "all" || user.role === roleFilter;
    const matchStatus = statusFilter === "all" || (statusFilter === "active" ? user.is_active : !user.is_active);
    return matchText && matchRole && matchStatus;
  });
  const filteredAudit = audit.filter(item =>
    `${item.action} ${item.actor_name ?? ""} ${item.entity_type} ${item.details}`.toLowerCase().includes(auditSearch.toLowerCase())
  );
  const date = (value: string | null) => value ? formatColomboDateTime(value) : "Never";
  const detail = (value: string) => { try { return JSON.stringify(JSON.parse(value)); } catch { return value; } };

  return <div className="staff-workspace">
    <div className="staff-toolbar"><div><h2>Staff administration</h2><p>Manage access to this restaurant's POS.</p></div><button className="primary-button" onClick={() => { setShowCreate(v => !v); setEditing(null); }}><Plus size={16} /> Add staff member</button></div>
    {error ? <div className="staff-alert error">{error}</div> : null}
    {notice ? <div className="staff-alert success">{notice}</div> : null}
    {overview ? <div className="staff-stats">
      <article><span>Total accounts</span><b>{overview.total_users}</b></article><article><span>Active accounts</span><b>{overview.active_users}</b></article><article><span>Cashiers</span><b>{overview.cashier_count}</b></article><article><span>Waiters</span><b>{overview.waiter_count}</b></article><article><span>Disabled</span><b>{overview.disabled_users}</b></article>
    </div> : null}
    {createdCredentials ? <section className="panel credential-panel"><div className="panel-heading"><div><h2>Temporary login details</h2><p>Shown once. Copy and share privately with this staff member.</p></div><button className="staff-quiet-button" onClick={() => setCreatedCredentials(null)}>Close</button></div><div className="staff-credentials"><div><small>NAME</small><b>{createdCredentials.display_name}</b></div><div><small>USERNAME</small><b>{createdCredentials.username}</b></div><div><small>TEMPORARY PASSWORD</small><b>{createdCredentials.temporary_password}</b></div><button className="staff-copy-button" onClick={() => void navigator.clipboard?.writeText(`F DORA login\nUsername: ${createdCredentials.username}\nTemporary password: ${createdCredentials.temporary_password}\nChange this password after first sign-in.`)}>Copy login details</button></div><p className="module-note">The staff member will be required to change this temporary password at first sign-in.</p></section> : null}
    {showCreate ? <section className="panel staff-form-panel"><div className="panel-heading"><div><h2>Create staff account</h2><p>Only cashier and waiter accounts can be created here.</p></div><button className="staff-quiet-button" onClick={() => setShowCreate(false)}>Cancel</button></div><form className="staff-form" onSubmit={createStaff}><label>Display name<input required maxLength={120} value={form.display_name} onChange={e => setForm(v => ({ ...v, display_name: e.target.value }))} placeholder="e.g. Nimal Perera" /></label><label>Username<input required minLength={3} maxLength={80} pattern="[A-Za-z0-9._-]+" value={form.username} onChange={e => setForm(v => ({ ...v, username: e.target.value }))} placeholder="e.g. cashier01" /></label><label>Role<select value={form.role} onChange={e => setForm(v => ({ ...v, role: e.target.value }))}><option value="cashier">Cashier</option><option value="waiter">Waiter</option></select></label><button className="auth-submit" disabled={busy}>{busy ? "Creating…" : "Create account"}</button></form></section> : null}
    {editing ? <section className="panel staff-form-panel"><div className="panel-heading"><div><h2>Edit {editing.display_name}</h2><p>Update the display name or assigned role.</p></div><button className="staff-quiet-button" onClick={() => setEditing(null)}>Cancel</button></div><form className="staff-form" onSubmit={saveEdit}><label>Display name<input required maxLength={120} value={editForm.display_name} onChange={e => setEditForm(v => ({ ...v, display_name: e.target.value }))} /></label><label>Role<select value={editForm.role} onChange={e => setEditForm(v => ({ ...v, role: e.target.value }))}><option value="cashier">Cashier</option><option value="waiter">Waiter</option></select></label><button className="auth-submit" disabled={busy}>{busy ? "Saving…" : "Save changes"}</button></form></section> : null}
    <section className="panel staff-list-panel">
      <div className="panel-heading"><div><h2>Staff accounts</h2><p>Account status and recent sign-in activity</p></div><span className="period-tag">{filtered.length} OF {users.length} ACCOUNTS</span></div>
      <div className="filter-bar">
        <label className="filter-search"><Search size={15} /><input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search by name, username or role…" /></label>
        <label>Role<select value={roleFilter} onChange={e => setRoleFilter(e.target.value)}><option value="all">All roles</option><option value="owner">Owner</option><option value="cashier">Cashier</option><option value="waiter">Waiter</option></select></label>
        <label>Status<select value={statusFilter} onChange={e => setStatusFilter(e.target.value)}><option value="all">All statuses</option><option value="active">Active</option><option value="disabled">Disabled</option></select></label>
        <button className="filter-button" onClick={() => { setSearch(""); setRoleFilter("all"); setStatusFilter("all"); }}>Clear</button>
        <button className="filter-button" onClick={() => void refresh()} disabled={loading}>↻ Refresh</button>
      </div>
      {loading ? <div className="staff-empty">Loading staff accounts…</div> : filtered.length === 0 ? <div className="staff-empty">No matching staff accounts found.</div> : <div className="staff-table-wrap"><table className="staff-table"><thead><tr><th>STAFF MEMBER</th><th>ROLE</th><th>STATUS</th><th>LAST LOGIN</th><th>CREATED</th><th>ACTIONS</th></tr></thead><tbody>{filtered.map(user => <tr key={user.id}><td><b>{user.display_name}</b><small>@{user.username}</small></td><td><span className="role-pill">{user.role}</span></td><td><span className={user.is_active ? "staff-status active" : "staff-status disabled"}>{user.is_active ? "Active" : "Disabled"}</span></td><td>{date(user.last_login_at)}</td><td>{date(user.created_at)}</td><td>{user.role === "owner" ? <span className="owner-label">Protected owner</span> : <div className="staff-actions"><button onClick={() => { setEditing(user); setShowCreate(false); setEditForm({ display_name: user.display_name, role: user.role }); }}>Edit</button><button onClick={() => void resetPassword(user)} disabled={busy || !user.is_active} title={user.is_active ? "Generate a temporary password" : "Reactivate this account before resetting its password"}>Reset password</button><button className={user.is_active ? "danger-action" : "activate-action"} onClick={() => void toggleActive(user)} disabled={busy}>{user.is_active ? "Disable" : "Reactivate"}</button></div>}</td></tr>)}</tbody></table></div>}
    </section>
    <section className="panel audit-panel">
      <div className="panel-heading"><div><h2>Recent audit history</h2><p>Latest 100 recorded administration and POS events</p></div><span className="period-tag">AUDIT LOG</span></div>
      <div className="filter-bar">
        <label className="filter-search"><Search size={15} /><input value={auditSearch} onChange={e => setAuditSearch(e.target.value)} placeholder="Filter audit log by action, user or details…" /></label>
        {auditSearch && <button className="filter-button" onClick={() => setAuditSearch("")}>Clear</button>}
      </div>
      {loading ? <div className="staff-empty">Loading audit history…</div> : filteredAudit.length === 0 ? <div className="staff-empty">No matching audit events found.</div> : <div className="audit-list">{filteredAudit.map(item => <article key={item.id}><span className="audit-marker" /><div><b>{item.action.replaceAll(".", " ")}</b><p>{item.actor_name ?? "System"} · {item.entity_type}{item.entity_id ? ` · ${item.entity_id.slice(0, 8)}` : ""}</p><small>{detail(item.details)}</small></div><time>{date(item.created_at)}</time></article>)}</div>}
    </section>
    {overview ? <p className="module-note">Installation ID: {overview.installation_id} · External registry: {overview.registry_enabled ? "Enabled" : "Disabled"}. This installation is not shared with a central service unless the Owner enables it.</p> : null}
  </div>;
}


type CatalogCategory = { id: string; name: string; sort_order: number };
type CatalogProduct = { id: string; category_id: string | null; category_name: string | null; name: string; description: string | null; current_price: string; is_available: boolean; image_data: string | null };

function resizeFoodImage(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("Could not read the selected image."));
    reader.onload = () => {
      const img = new Image();
      img.onerror = () => reject(new Error("Unsupported image file."));
      img.onload = () => {
        const maxSide = 320;
        const scale = Math.min(1, maxSide / Math.max(img.width, img.height));
        const width = Math.max(1, Math.round(img.width * scale));
        const height = Math.max(1, Math.round(img.height * scale));
        const canvas = document.createElement("canvas");
        canvas.width = width;
        canvas.height = height;
        const ctx = canvas.getContext("2d");
        if (!ctx) { reject(new Error("Could not process the image.")); return; }
        ctx.drawImage(img, 0, 0, width, height);
        resolve(canvas.toDataURL("image/jpeg", 0.82));
      };
      img.src = String(reader.result || "");
    };
    reader.readAsDataURL(file);
  });
}

function ProductManagement({ token, role }: { token: string; role: string }) {
  const [categories, setCategories] = useState<CatalogCategory[]>([]);
  const [products, setProducts] = useState<CatalogProduct[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [categoryName, setCategoryName] = useState("");
  const [productForm, setProductForm] = useState({ name: "", category_id: "", description: "", current_price: "", image_data: "" });
  const [saving, setSaving] = useState(false);
  const [search, setSearch] = useState("");
  const [categoryFilter, setCategoryFilter] = useState("all");
  const [statusFilter, setStatusFilter] = useState("all");

  async function refresh() {
    setLoading(true); setError("");
    try {
      const [categoryRows, productRows] = await Promise.all([
        apiRequest<CatalogCategory[]>("/api/v1/categories", undefined, token),
        apiRequest<CatalogProduct[]>("/api/v1/products", undefined, token)
      ]);
      setCategories(categoryRows); setProducts(productRows);
    } catch (err) { setError(err instanceof Error ? err.message : "Unable to load menu."); }
    finally { setLoading(false); }
  }
  useEffect(() => { void refresh(); }, [token]);

  async function createCategory(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setSaving(true); setError(""); setNotice("");
    try {
      await apiRequest<CatalogCategory>("/api/v1/categories", { name: categoryName, sort_order: categories.length }, token, "POST");
      setCategoryName(""); setNotice("Category created."); await refresh();
    } catch (err) { setError(err instanceof Error ? err.message : "Could not create category."); }
    finally { setSaving(false); }
  }

  async function createProduct(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setSaving(true); setError(""); setNotice("");
    try {
      await apiRequest<CatalogProduct>("/api/v1/products", {
        name: productForm.name, category_id: productForm.category_id || null,
        description: productForm.description || null, current_price: productForm.current_price,
        is_available: true, image_data: productForm.image_data || null
      }, token, "POST");
      setProductForm({ name: "", category_id: "", description: "", current_price: "", image_data: "" });
      setNotice("Product added to the menu."); await refresh();
    } catch (err) { setError(err instanceof Error ? err.message : "Could not create product."); }
    finally { setSaving(false); }
  }

  async function toggleAvailability(product: CatalogProduct) {
    setError(""); setNotice("");
    try {
      await apiRequest<{ message: string }>(`/api/v1/products/${product.id}`, { is_available: !product.is_available }, token, "PATCH");
      setNotice(`${product.name} marked ${product.is_available ? "unavailable" : "available"}.`);
      await refresh();
    } catch (err) { setError(err instanceof Error ? err.message : "Could not update product."); }
  }

  const filteredProducts = products.filter(p => {
    const matchText = `${p.name} ${p.description || ""} ${p.category_name || ""}`.toLowerCase().includes(search.toLowerCase());
    const matchCat = categoryFilter === "all" || (categoryFilter === "uncategorised" ? !p.category_id : p.category_id === categoryFilter);
    const matchStatus = statusFilter === "all" || (statusFilter === "available" ? p.is_available : !p.is_available);
    return matchText && matchCat && matchStatus;
  });

  return <div className="catalog-workspace">
    <div className="catalog-heading"><div><h2>Menu catalogue</h2><p>Manage the products and prices shown at the point of sale.</p></div><span className="period-tag">{filteredProducts.length} OF {products.length} PRODUCTS</span></div>
    {error && <div className="auth-alert">{error}</div>}{notice && <div className="auth-alert success">{notice}</div>}
    {role === "owner" && <div className="catalog-forms">
      <form className="panel catalog-form" onSubmit={createCategory}>
        <h3>New category</h3><p>Organise menu items into sections.</p>
        <label className="auth-field"><span>Category name</span><input value={categoryName} onChange={e => setCategoryName(e.target.value)} maxLength={80} placeholder="e.g. Rice & Curry" required /></label>
        <button className="primary-button" disabled={saving}>Add category</button>
      </form>
      <form className="panel catalog-form" onSubmit={createProduct}>
        <h3>Add product</h3><p>Set the menu item name and selling price.</p>
        <label className="auth-field"><span>Product name</span><input value={productForm.name} onChange={e => setProductForm(v => ({ ...v, name: e.target.value }))} maxLength={140} placeholder="e.g. Chicken Kottu" required /></label>
        <label className="auth-field"><span>Category</span><select value={productForm.category_id} onChange={e => setProductForm(v => ({ ...v, category_id: e.target.value }))}><option value="">Uncategorised</option>{categories.map(category => <option key={category.id} value={category.id}>{category.name}</option>)}</select></label>
        <label className="auth-field"><span>Description (optional)</span><input value={productForm.description} onChange={e => setProductForm(v => ({ ...v, description: e.target.value }))} maxLength={500} placeholder="Short description" /></label>
        <label className="auth-field"><span>Price (LKR)</span><input type="number" min="0" max="9999999999.99" step="0.01" value={productForm.current_price} onChange={e => setProductForm(v => ({ ...v, current_price: e.target.value }))} placeholder="1250.00" required /></label>
        <label className="auth-field"><span>Food image (optional)</span><input type="file" accept="image/*" onChange={e => {
          const file = e.target.files?.[0];
          if (!file) return;
          void resizeFoodImage(file)
            .then(dataUrl => setProductForm(v => ({ ...v, image_data: dataUrl })))
            .catch(err => setError(err instanceof Error ? err.message : "Could not load image."));
          e.target.value = "";
        }} /></label>
        {productForm.image_data && <div className="food-image-preview"><img src={productForm.image_data} alt="Food preview" /><button type="button" className="filter-button" onClick={() => setProductForm(v => ({ ...v, image_data: "" }))}>Remove image</button></div>}
        <button className="primary-button" disabled={saving || !productForm.current_price}>Add product</button>
      </form>
    </div>}
    <section className="panel catalog-list">
      <div className="panel-heading"><div><h2>Available menu items</h2><p>Current selling prices. Historical order prices will remain unchanged.</p></div><button className="text-button" onClick={() => void refresh()}>Refresh ↻</button></div>
      <div className="filter-bar">
        <label className="filter-search"><Search size={15} /><input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search product or description…" /></label>
        <label>Category<select value={categoryFilter} onChange={e => setCategoryFilter(e.target.value)}><option value="all">All categories</option><option value="uncategorised">Uncategorised</option>{categories.map(c => <option key={c.id} value={c.id}>{c.name}</option>)}</select></label>
        <label>Status<select value={statusFilter} onChange={e => setStatusFilter(e.target.value)}><option value="all">All</option><option value="available">Available</option><option value="unavailable">Unavailable</option></select></label>
        <button className="filter-button" onClick={() => { setSearch(""); setCategoryFilter("all"); setStatusFilter("all"); }}>Clear</button>
      </div>
      {loading ? <p className="catalog-empty">Loading menu…</p> : filteredProducts.length === 0 ? <p className="catalog-empty">No products match your filters.</p> :
        <div className="catalog-table"><div className="catalog-row catalog-table-head"><span>PRODUCT</span><span>CATEGORY</span><span>PRICE</span><span>STATUS</span>{role === "owner" && <span>ACTION</span>}</div>
          {filteredProducts.map(product => <div className="catalog-row" key={product.id}><div className="catalog-product-cell">{product.image_data && <img src={product.image_data} alt={product.name} className="catalog-thumb" />}<div><b>{product.name}</b>{product.description && <small>{product.description}</small>}</div></div><span>{product.category_name || "Uncategorised"}</span><strong>Rs. {Number(product.current_price).toLocaleString("en-LK", { minimumFractionDigits: 2 })}</strong><span className={product.is_available ? "catalog-available" : "catalog-unavailable"}>{product.is_available ? "Available" : "Unavailable"}</span>{role === "owner" && <button className="text-button" onClick={() => void toggleAvailability(product)}>{product.is_available ? "Disable" : "Enable"}</button>}</div>)}
        </div>}
    </section>
  </div>;
}


type CashSession = {
  id: string; business_date: string; opening_cash: string; cash_sales: string;
  cash_expenses: string; expected_closing_cash: string; opened_by: string;
  opened_at: string; closed_by: string | null; actual_closing_cash: string | null;
  variance: string | null; closed_at: string | null;
};

type PaidCheckoutReceipt = PrintableReceipt & { bill_id: string; order_id: string; message: string };

function PointOfSale({ token, role, onOpenCash }: { token: string; role: string; onOpenCash: () => void }) {
  const [products, setProducts] = useState<CatalogProduct[]>([]);
  const [categories, setCategories] = useState<CatalogCategory[]>([]);
  const [cashSession, setCashSession] = useState<CashSession | null>(null);
  const [openingInput, setOpeningInput] = useState("");
  const [orderType, setOrderType] = useState<"dine_in" | "takeaway">("dine_in");
  const [customerName, setCustomerName] = useState("");
  const [paymentMethod, setPaymentMethod] = useState<"cash" | "card" | "bank_transfer" | "other">("cash");
  const [amountReceived, setAmountReceived] = useState("");
  const [categoryId, setCategoryId] = useState("all");
  const [search, setSearch] = useState("");
  const [priceSort, setPriceSort] = useState<"default" | "low" | "high">("default");
  const [cart, setCart] = useState<Record<string, number>>({});
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [receipt, setReceipt] = useState<PaidCheckoutReceipt | null>(null);

  const today = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Colombo" });
  const isRegisterOpen = !!cashSession && !cashSession.closed_at;
  const closedToday = !!cashSession && !!cashSession.closed_at && cashSession.business_date === today;
  const canTakePayment = role === "owner" || role === "cashier";

  async function refresh() {
    setLoading(true); setError("");
    try {
      const [p, c, cs] = await Promise.all([
        apiRequest<CatalogProduct[]>("/api/v1/products", undefined, token),
        apiRequest<CatalogCategory[]>("/api/v1/categories", undefined, token),
        apiRequest<CashSession | null>("/api/v1/cash-session", undefined, token)
      ]);
      setProducts(p.filter(item => item.is_available));
      setCategories(c);
      setCashSession(cs);
    } catch (err) { setError(err instanceof Error ? err.message : "Could not load point of sale."); }
    finally { setLoading(false); }
  }
  useEffect(() => { void refresh(); }, [token]);

  async function openRegisterNow(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true); setError("");
    try {
      const opened = await apiRequest<CashSession>("/api/v1/cash-sessions", { opening_cash: openingInput }, token);
      setCashSession(opened);
      setOpeningInput("");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not open the cash register.");
    } finally {
      setSaving(false);
    }
  }

  const visibleProducts = products
    .filter(p =>
      (categoryId === "all" || p.category_id === categoryId) &&
      (p.name.toLowerCase().includes(search.toLowerCase()) || (p.category_name || "").toLowerCase().includes(search.toLowerCase()))
    )
    .sort((a, b) => {
      if (priceSort === "low") return Number(a.current_price) - Number(b.current_price);
      if (priceSort === "high") return Number(b.current_price) - Number(a.current_price);
      return 0;
    });

  const cartLines = products.filter(p => (cart[p.id] || 0) > 0);
  const total = cartLines.reduce((sum, p) => sum + Number(p.current_price) * cart[p.id], 0);
  const receivedNum = Number(amountReceived);
  const changeAmount = paymentMethod === "cash" && amountReceived.trim() !== "" && Number.isFinite(receivedNum)
    ? receivedNum - total
    : null;

  function add(product: CatalogProduct) {
    if (!isRegisterOpen) {
      setError("Enter opening cash to open the register before adding order items.");
      return;
    }
    setReceipt(null);
    setCart(v => ({ ...v, [product.id]: Math.min((v[product.id] || 0) + 1, 99) }));
  }

  function changeQuantity(id: string, amount: number) {
    setCart(v => {
      const next = { ...v };
      const quantity = (next[id] || 0) + amount;
      if (quantity <= 0) delete next[id];
      else next[id] = Math.min(quantity, 99);
      return next;
    });
  }

  async function checkoutAndPay() {
    if (!isRegisterOpen) { setError("Open today's cash register before taking orders."); return; }
    if (!canTakePayment) { setError("Only Owner or Cashier accounts can complete order payment."); return; }
    if (!cartLines.length) { setError("Add at least one product to the order."); return; }
    if (paymentMethod === "cash") {
      if (!amountReceived.trim() || !Number.isFinite(receivedNum) || receivedNum < total) {
        setError("Enter cash received equal to or greater than the total amount.");
        return;
      }
    }
    setSaving(true); setError(""); setReceipt(null);
    try {
      const result = await apiRequest<PaidCheckoutReceipt>("/api/v1/pos/checkout", {
        order_type: orderType,
        customer_name: customerName.trim() || null,
        payment_method: paymentMethod,
        amount_received: paymentMethod === "cash" ? amountReceived.trim() : total.toFixed(2),
        items: cartLines.map(p => ({ product_id: p.id, quantity: cart[p.id] }))
      }, token, "POST");
      setReceipt(result);
      setCart({});
      setCustomerName("");
      setAmountReceived("");
      await refresh();
    } catch (err) { setError(err instanceof Error ? err.message : "Could not complete order and payment."); }
    finally { setSaving(false); }
  }

  return <div className="pos-workspace">
    <div className="pos-toolbar">
      <div><h2>Point of Sale</h2><p>Order and pay at the same time — no separate table or kitchen queue.</p></div>
      <div className="pos-toolbar-actions">
        {isRegisterOpen && cashSession && (
          <span className="pos-register-chip"><i /> Register Open · Opening Rs. {formatMoney(cashSession.opening_cash)} · Sales Rs. {formatMoney(cashSession.cash_sales)}</span>
        )}
        <button className="text-button" onClick={() => void refresh()}>Refresh ↻</button>
      </div>
    </div>

    {error && <div className="auth-alert">{error}</div>}

    {!loading && !isRegisterOpen && (
      <section className="panel pos-register-gate">
        <div className="cash-panel-heading">
          <span className="cash-panel-icon"><Wallet size={22} /></span>
          <div>
            <h2>{closedToday ? "Today's cash register is already closed" : "Enter opening cash to start taking orders"}</h2>
            <p>{closedToday
              ? `Business date ${today} has been closed. A new cash register session can be opened on the next business date.`
              : "Orders can only be created after entering today's opening cash float."}</p>
          </div>
          {!closedToday && <button className="filter-button" onClick={onOpenCash}>Open Cash Closing tab</button>}
        </div>
        {!closedToday && canTakePayment && (
          <form className="cash-open-form" onSubmit={openRegisterNow}>
            <label>Opening cash balance (LKR)
              <input required inputMode="decimal" pattern="[0-9]+(\.[0-9]{1,2})?" value={openingInput} onChange={e => setOpeningInput(e.target.value)} placeholder="e.g. 5000.00" />
            </label>
            <button className="primary-button" disabled={saving}>{saving ? "Opening…" : "Open Cash Register & Start"}</button>
          </form>
        )}
      </section>
    )}

    {receipt && (
      <div className="pos-receipt-box">
        <div className="pos-success">
          <b>Bill #{receipt.bill_number} · Order #{receipt.order_number} Paid & Completed</b>
          <span>{receipt.order_type === "dine_in" ? "Dine In" : "Takeaway"} · Rs. {formatMoney(receipt.total_amount)} · {receipt.payment_method.toUpperCase()}</span>
        </div>
        <ReceiptCard receipt={receipt} onClose={() => setReceipt(null)} />
      </div>
    )}

    <div className={`pos-order-controls ${!isRegisterOpen ? "pos-locked" : ""}`}>
      <div className="pos-type-switch">
        <button className={orderType === "dine_in" ? "selected" : ""} onClick={() => setOrderType("dine_in")}>Dine In</button>
        <button className={orderType === "takeaway" ? "selected" : ""} onClick={() => setOrderType("takeaway")}>Takeaway</button>
      </div>
      <input className="pos-customer-input" value={customerName} maxLength={120} onChange={e => setCustomerName(e.target.value)} placeholder="Customer name (optional, defaults to Guest)" />
    </div>

    <div className={`pos-main-grid ${!isRegisterOpen ? "pos-locked" : ""}`}>
      <section className="panel pos-menu">
        <div className="panel-heading"><div><h2>Menu</h2><p>Select items to add directly to the customer bill.</p></div><span className="period-tag">{visibleProducts.length} ITEMS</span></div>
        <div className="filter-bar">
          <label className="filter-search"><Search size={15} /><input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search menu items…" /></label>
          <label>Sort<select value={priceSort} onChange={e => setPriceSort(e.target.value as "default" | "low" | "high")}><option value="default">Default order</option><option value="low">Price: Low → High</option><option value="high">Price: High → Low</option></select></label>
          {(search || categoryId !== "all" || priceSort !== "default") && (
            <button className="filter-button" onClick={() => { setSearch(""); setCategoryId("all"); setPriceSort("default"); }}>Clear</button>
          )}
        </div>
        <div className="pos-categories"><button className={categoryId === "all" ? "active" : ""} onClick={() => setCategoryId("all")}>All items</button>{categories.map(c => <button key={c.id} className={categoryId === c.id ? "active" : ""} onClick={() => setCategoryId(c.id)}>{c.name}</button>)}</div>
        {loading ? <p className="catalog-empty">Loading menu…</p> : <div className="pos-product-grid">{visibleProducts.map(product => <button className="pos-product" disabled={!isRegisterOpen} key={product.id} onClick={() => add(product)}>{product.image_data && <img src={product.image_data} alt={product.name} className="pos-product-img" />}<span><b>{product.name}</b><small>{product.category_name || "Menu item"}</small></span><strong>Rs. {Number(product.current_price).toLocaleString("en-LK", { minimumFractionDigits: 2 })}</strong><i>+ Add</i></button>)}</div>}
        {!loading && visibleProducts.length === 0 && <p className="catalog-empty">No available products match your search.</p>}
      </section>

      <section className="panel pos-cart">
        <div className="panel-heading"><div><h2>Current order & payment</h2><p>{cartLines.length} item(s)</p></div><button className="text-button" onClick={() => { setCart({}); setAmountReceived(""); }}>Clear</button></div>
        {cartLines.length === 0 ? <div className="pos-cart-empty"><ShoppingBag size={28} /><b>Your order is empty</b><small>{isRegisterOpen ? "Tap menu items to build the bill." : "Open the cash register first to add items."}</small></div> : <div className="pos-cart-lines">{cartLines.map(product => <div className="pos-cart-line" key={product.id}><div><b>{product.name}</b><small>Rs. {Number(product.current_price).toLocaleString("en-LK", { minimumFractionDigits: 2 })} each</small></div><div className="pos-quantity"><button onClick={() => changeQuantity(product.id, -1)}>−</button><b>{cart[product.id]}</b><button onClick={() => changeQuantity(product.id, 1)}>+</button></div><strong>Rs. {(Number(product.current_price) * cart[product.id]).toLocaleString("en-LK", { minimumFractionDigits: 2 })}</strong></div>)}</div>}
        <div className="pos-total"><span>Grand Total</span><b>Rs. {total.toLocaleString("en-LK", { minimumFractionDigits: 2 })}</b></div>

        <div className="pos-payment-box">
          <label>Payment method
            <select value={paymentMethod} onChange={e => setPaymentMethod(e.target.value as "cash" | "card" | "bank_transfer" | "other")}>
              <option value="cash">Cash</option>
              <option value="card">Card</option>
              <option value="bank_transfer">Bank transfer</option>
              <option value="other">Other</option>
            </select>
          </label>
          {paymentMethod === "cash" && (
            <>
              <label>Cash received (LKR)
                <input inputMode="decimal" value={amountReceived} onChange={e => setAmountReceived(e.target.value)} placeholder={total > 0 ? total.toFixed(2) : "0.00"} />
              </label>
              {total > 0 && (
                <div className="pos-quick-cash">
                  <button type="button" onClick={() => setAmountReceived(total.toFixed(2))}>Exact (Rs. {total.toFixed(0)})</button>
                  {[500, 1000, 2000, 5000].map(amt => <button type="button" key={amt} onClick={() => setAmountReceived(String(amt))}>Rs. {amt}</button>)}
                </div>
              )}
              <div className="cash-change-row">
                <span>Change to return</span>
                <b className={changeAmount !== null && changeAmount < 0 ? "cash-negative" : ""}>
                  {changeAmount === null ? "—" : changeAmount < 0 ? `Short Rs. ${formatMoney(Math.abs(changeAmount))}` : `Rs. ${formatMoney(changeAmount)}`}
                </b>
              </div>
            </>
          )}
        </div>

        <button
          className="primary-button pos-submit"
          disabled={saving || loading || !isRegisterOpen || !canTakePayment || cartLines.length === 0 || (paymentMethod === "cash" && (!amountReceived.trim() || !Number.isFinite(receivedNum) || receivedNum < total))}
          onClick={() => void checkoutAndPay()}
        >
          {saving ? "Completing & Billing…" : !canTakePayment ? "Cashier or Owner required" : "Complete Order & Pay"}
        </button>
      </section>
    </div>
  </div>;
}


type HistoricalBill = {
  id: string; bill_number: number; order_number: number; order_type: string; table_number: string | null;
  customer_name: string | null; subtotal: string; total_amount: string; amount_received: string; change_given: string;
  payment_method: string; cashier_name: string; paid_at: string;
};
type HistoricalReceipt = HistoricalBill & PrintableReceipt;

function BillHistory({ token }: { token: string }) {
  const [bills, setBills] = useState<HistoricalBill[]>([]);
  const [selected, setSelected] = useState<HistoricalReceipt | null>(null);
  const [search, setSearch] = useState("");
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [orderTypeFilter, setOrderTypeFilter] = useState("all");
  const [methodFilter, setMethodFilter] = useState("all");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function refresh() {
    setLoading(true); setError("");
    try { setBills(await apiRequest<HistoricalBill[]>("/api/v1/bills", undefined, token)); }
    catch (e) { setError(e instanceof Error ? e.message : "Could not load paid bill history."); }
    finally { setLoading(false); }
  }
  useEffect(() => { void refresh(); }, [token]);

  async function openReceipt(id: string) {
    setBusy(true); setError("");
    try { setSelected(await apiRequest<HistoricalReceipt>("/api/v1/bills/" + id, undefined, token)); }
    catch (e) { setError(e instanceof Error ? e.message : "Could not retrieve this receipt."); }
    finally { setBusy(false); }
  }

  const filtered = bills.filter(b => {
    const haystack = [b.bill_number, b.order_number, b.cashier_name, b.order_type, b.customer_name || "", b.payment_method].join(" ").toLowerCase();
    const day = colomboIsoDate(b.paid_at);
    const matchType = orderTypeFilter === "all" || b.order_type === orderTypeFilter;
    const matchMethod = methodFilter === "all" || b.payment_method === methodFilter;
    return haystack.includes(search.toLowerCase()) && (!fromDate || day >= fromDate) && (!toDate || day <= toDate) && matchType && matchMethod;
  });

  return <div className="bill-history-workspace">
    <section className="panel bill-history-panel">
      <div className="panel-heading"><div><h2>Paid bill history</h2><p>Search and filter completed orders and retrieve B&W printable bills.</p></div><button className="text-button" onClick={() => void refresh()} disabled={loading}>Refresh ↻</button></div>
      {error && <div className="auth-alert">{error}</div>}
      <div className="filter-bar">
        <label className="filter-search"><Search size={15} /><input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search bill #, order #, customer, cashier…" /></label>
        <label>Service<select value={orderTypeFilter} onChange={e => setOrderTypeFilter(e.target.value)}><option value="all">All types</option><option value="dine_in">Dine In</option><option value="takeaway">Takeaway</option></select></label>
        <label>Payment<select value={methodFilter} onChange={e => setMethodFilter(e.target.value)}><option value="all">All methods</option><option value="cash">Cash</option><option value="card">Card</option><option value="bank_transfer">Bank transfer</option><option value="other">Other</option></select></label>
        <label>From<input type="date" value={fromDate} onChange={e => setFromDate(e.target.value)} /></label>
        <label>To<input type="date" value={toDate} onChange={e => setToDate(e.target.value)} /></label>
        <button className="filter-button" onClick={() => { setSearch(""); setFromDate(""); setToDate(""); setOrderTypeFilter("all"); setMethodFilter("all"); }}>Clear</button>
      </div>
      <div className="bill-history-count">{loading ? "Loading transactions…" : `${filtered.length} of ${bills.length} paid bills · latest 500`}</div>
      {loading ? <div className="staff-empty">Loading bill history…</div> : filtered.length === 0 ? <div className="staff-empty">No paid bills match your search or filters.</div> :
        <div className="bill-history-table-wrap"><table className="bill-history-table"><thead><tr><th>BILL</th><th>SERVICE / GUEST</th><th>PAID AT</th><th>CASHIER</th><th>TOTAL</th><th>PAYMENT</th><th></th></tr></thead><tbody>{filtered.map(b => <tr key={b.id}><td><b>#{b.bill_number}</b><small>Order #{b.order_number}</small></td><td>{b.order_type === "dine_in" ? "Dine In" : "Takeaway"}<small>{b.customer_name || "Guest"}</small></td><td>{formatColomboDateTime(b.paid_at)}</td><td>{b.cashier_name}</td><td><strong>Rs. {formatMoney(b.total_amount)}</strong></td><td><span className="history-paid-tag">{b.payment_method.replace("_", " ")}</span></td><td><button className="history-view-button" onClick={() => void openReceipt(b.id)} disabled={busy}>View / Print Bill</button></td></tr>)}</tbody></table></div>}
    </section>
    {selected && <ReceiptCard receipt={selected} onClose={() => setSelected(null)} subtitle="Original Transaction · Read-only Copy" />}
  </div>;
}


type ExpenseCategory = { id: string; name: string };
type ExpenseRecord = {
  id: string; expense_number: number; category: string; description: string; amount: string;
  method: string; status: string; receipt_reference: string | null; recorded_by: string;
  recorded_at: string; cancelled_by: string | null; cancelled_at: string | null;
  cancellation_reason: string | null;
};

function ExpenseManagement({ token, role }: { token: string; role: string }) {
  const [categories, setCategories] = useState<ExpenseCategory[]>([]);
  const [expenses, setExpenses] = useState<ExpenseRecord[]>([]);
  const [categoryId, setCategoryId] = useState("");
  const [description, setDescription] = useState("");
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState("cash");
  const [reference, setReference] = useState("");
  const [newCategory, setNewCategory] = useState("");
  const [search, setSearch] = useState("");
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [categoryFilter, setCategoryFilter] = useState("all");
  const [methodFilter, setMethodFilter] = useState("all");
  const [statusFilter, setStatusFilter] = useState("all");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const isOwner = role === "owner";
  const canRecord = isOwner || role === "cashier";

  async function refresh() {
    setLoading(true); setError("");
    try {
      const [nextCategories, nextExpenses] = await Promise.all([
        apiRequest<ExpenseCategory[]>("/api/v1/expense-categories", undefined, token),
        apiRequest<ExpenseRecord[]>("/api/v1/expenses", undefined, token)
      ]);
      setCategories(nextCategories); setExpenses(nextExpenses);
      setCategoryId(current => current || nextCategories[0]?.id || "");
    } catch (e) { setError(e instanceof Error ? e.message : "Unable to load expenses."); }
    finally { setLoading(false); }
  }
  useEffect(() => { void refresh(); }, [token]);

  async function recordExpense(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setBusy(true); setError(""); setNotice("");
    const chosenCat = categories.find(c => c.id === categoryId)?.name || "";
    try {
      await apiRequest<ExpenseRecord>("/api/v1/expenses", {
        category: chosenCat, category_id: categoryId, description, amount, method, receipt_reference: reference
      }, token);
      setDescription(""); setAmount(""); setReference("");
      setNotice("Expense recorded successfully."); await refresh();
    } catch (e) { setError(e instanceof Error ? e.message : "Could not record this expense."); }
    finally { setBusy(false); }
  }

  async function addCategory(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setBusy(true); setError(""); setNotice("");
    try {
      const created = await apiRequest<ExpenseCategory>("/api/v1/expense-categories", { name: newCategory }, token);
      setCategories(current => [...current, created].sort((a, b) => a.name.localeCompare(b.name)));
      setCategoryId(created.id); setNewCategory(""); setNotice("Expense category created.");
    } catch (e) { setError(e instanceof Error ? e.message : "Could not create category."); }
    finally { setBusy(false); }
  }

  async function cancelExpense(expense: ExpenseRecord) {
    const reason = window.prompt("Enter the reason for cancelling expense #" + expense.expense_number + ":");
    if (reason === null) return;
    if (reason.trim().length < 5) { setError("Please enter a cancellation reason of at least 5 characters."); return; }
    setBusy(true); setError(""); setNotice("");
    try {
      await apiRequest<{ message: string }>("/api/v1/expenses/" + expense.id + "/cancel", { reason }, token);
      setNotice("Expense #" + expense.expense_number + " cancelled."); await refresh();
    } catch (e) { setError(e instanceof Error ? e.message : "Could not cancel this expense."); }
    finally { setBusy(false); }
  }

  const filtered = expenses.filter(e => {
    const day = colomboIsoDate(e.recorded_at);
    const haystack = [e.expense_number, e.category, e.description, e.method, e.recorded_by, e.status, e.receipt_reference || ""].join(" ").toLowerCase();
    const matchCat = categoryFilter === "all" || e.category === categoryFilter;
    const matchMethod = methodFilter === "all" || e.method === methodFilter;
    const matchStatus = statusFilter === "all" || e.status === statusFilter;
    return haystack.includes(search.toLowerCase()) && (!fromDate || day >= fromDate) && (!toDate || day <= toDate) && matchCat && matchMethod && matchStatus;
  });
  const activeFilteredTotal = filtered.filter(e => e.status === "active").reduce((sum, e) => sum + Number(e.amount), 0);

  return <div className="expense-workspace">
    <section className="expense-summary">
      <article><span>Matching active expenses</span><b>{filtered.filter(e => e.status === "active").length}</b></article>
      <article><span>Filtered active total</span><b>Rs. {formatMoney(activeFilteredTotal)}</b></article>
      <article><span>Cancelled records</span><b>{filtered.filter(e => e.status === "cancelled").length}</b></article>
    </section>
    {error && <div className="staff-alert error">{error}</div>}
    {notice && <div className="staff-alert success">{notice}</div>}
    {canRecord && <section className="panel expense-form-panel">
      <div className="panel-heading"><div><h2>Record an expense</h2><p>Record restaurant spending with a category and payment method.</p></div></div>
      <form className="expense-form" onSubmit={recordExpense}>
        <label>Category<select required value={categoryId} onChange={e => setCategoryId(e.target.value)}><option value="">Select category</option>{categories.map(c => <option key={c.id} value={c.id}>{c.name}</option>)}</select></label>
        <label>Description<input required maxLength={1000} value={description} onChange={e => setDescription(e.target.value)} placeholder="e.g. Vegetables for today's preparation" /></label>
        <label>Amount (LKR)<input required inputMode="decimal" pattern="[0-9]+(\.[0-9]{1,2})?" value={amount} onChange={e => setAmount(e.target.value)} placeholder="0.00" /></label>
        <label>Payment method<select value={method} onChange={e => setMethod(e.target.value)}><option value="cash">Cash</option><option value="card">Card</option><option value="bank_transfer">Bank transfer</option><option value="other">Other</option></select></label>
        <label>Receipt reference <span className="optional-label">(optional)</span><input maxLength={160} value={reference} onChange={e => setReference(e.target.value)} placeholder="Receipt / invoice number" /></label>
        <button className="primary-button" disabled={busy || !categoryId}>{busy ? "Saving…" : "Record expense"}</button>
      </form>
      {isOwner && <form className="expense-category-form" onSubmit={addCategory}>
        <label>Add a category<input required maxLength={80} value={newCategory} onChange={e => setNewCategory(e.target.value)} placeholder="e.g. Utilities" /></label>
        <button className="filter-button" disabled={busy || !newCategory.trim()}>Add category</button>
      </form>}
    </section>}
    <section className="panel expense-history-panel">
      <div className="panel-heading"><div><h2>Expense history</h2><p>Filter and review recorded spending and cancellation details.</p></div><button className="text-button" onClick={() => void refresh()} disabled={loading}>Refresh ↻</button></div>
      <div className="filter-bar">
        <label className="filter-search"><Search size={15} /><input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search category, description, recorder…" /></label>
        <label>Category<select value={categoryFilter} onChange={e => setCategoryFilter(e.target.value)}><option value="all">All categories</option>{categories.map(c => <option key={c.id} value={c.name}>{c.name}</option>)}</select></label>
        <label>Method<select value={methodFilter} onChange={e => setMethodFilter(e.target.value)}><option value="all">All methods</option><option value="cash">Cash</option><option value="card">Card</option><option value="bank_transfer">Bank transfer</option><option value="other">Other</option></select></label>
        <label>Status<select value={statusFilter} onChange={e => setStatusFilter(e.target.value)}><option value="all">All</option><option value="active">Active</option><option value="cancelled">Cancelled</option></select></label>
        <label>From<input type="date" value={fromDate} onChange={e => setFromDate(e.target.value)} /></label>
        <label>To<input type="date" value={toDate} onChange={e => setToDate(e.target.value)} /></label>
        <button className="filter-button" onClick={() => { setSearch(""); setFromDate(""); setToDate(""); setCategoryFilter("all"); setMethodFilter("all"); setStatusFilter("all"); }}>Clear</button>
      </div>
      <div className="bill-history-count">{loading ? "Loading expenses…" : filtered.length + " of " + expenses.length + " expense records"}</div>
      {loading ? <div className="staff-empty">Loading expenses…</div> : filtered.length === 0 ? <div className="staff-empty">No expenses match your search or filters.</div> :
        <div className="bill-history-table-wrap"><table className="bill-history-table expense-table"><thead><tr><th>EXPENSE</th><th>CATEGORY / DESCRIPTION</th><th>RECORDED AT</th><th>RECORDED BY</th><th>METHOD</th><th>AMOUNT</th><th>STATUS</th><th></th></tr></thead><tbody>{filtered.map(e => <tr key={e.id}><td><b>#{e.expense_number}</b>{e.receipt_reference && <small>Ref: {e.receipt_reference}</small>}</td><td><b>{e.category}</b><small>{e.description}</small>{e.cancellation_reason && <small className="expense-cancel-reason">Reason: {e.cancellation_reason}</small>}</td><td>{formatColomboDateTime(e.recorded_at)}</td><td>{e.recorded_by}</td><td>{e.method.replace("_", " ")}</td><td><strong>Rs. {formatMoney(e.amount)}</strong></td><td><span className={e.status === "active" ? "history-paid-tag" : "expense-cancelled-tag"}>{e.status}</span></td><td>{isOwner && e.status === "active" ? <button className="history-view-button" disabled={busy} onClick={() => void cancelExpense(e)}>Cancel</button> : null}</td></tr>)}</tbody></table></div>}
      <small className="bill-footnote">Expense cancellation is Owner-only and requires a reason. Cancelled records remain in history for audit purposes.</small>
    </section>
  </div>;
}


function CashClosing({ token }: { token: string }) {
  const [session, setSession] = useState<CashSession | null>(null);
  const [history, setHistory] = useState<CashSession[]>([]);
  const [openingCash, setOpeningCash] = useState("");
  const [actualCash, setActualCash] = useState("");
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [statusFilter, setStatusFilter] = useState("all");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  const today = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Colombo" });
  const isOpen = !!session && !session.closed_at;
  const closedToday = !!session && !!session.closed_at && session.business_date === today;

  async function refresh() {
    setLoading(true); setError("");
    try {
      const [result, sessions] = await Promise.all([
        apiRequest<CashSession | null>("/api/v1/cash-session", undefined, token),
        apiRequest<CashSession[]>("/api/v1/cash-sessions", undefined, token)
      ]);
      setSession(result);
      setHistory(sessions);
      if (result && !result.closed_at) setActualCash(result.expected_closing_cash);
    } catch (e) { setError(e instanceof Error ? e.message : "Unable to load the cash register."); }
    finally { setLoading(false); }
  }
  useEffect(() => { void refresh(); }, [token]);

  async function openRegister(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setBusy(true); setError(""); setNotice("");
    try {
      const result = await apiRequest<CashSession>("/api/v1/cash-sessions", { opening_cash: openingCash }, token);
      setSession(result); setActualCash(result.expected_closing_cash); setOpeningCash("");
      setNotice("Cash register opened. You can now take orders in Point of Sale.");
      await refresh();
    } catch (e) { setError(e instanceof Error ? e.message : "Could not open the cash register."); }
    finally { setBusy(false); }
  }

  async function closeRegister(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!session || !isOpen) return;
    if (!window.confirm("Close today's cash register? No further orders or cash expenses can be added until tomorrow.")) return;
    setBusy(true); setError(""); setNotice("");
    try {
      const result = await apiRequest<CashSession>("/api/v1/cash-sessions/" + session.id + "/close", { actual_closing_cash: actualCash }, token);
      setSession(result);
      setNotice("Cash register closed. The closing variance has been recorded.");
      await refresh();
    } catch (e) { setError(e instanceof Error ? e.message : "Could not close the cash register."); }
    finally { setBusy(false); }
  }

  const variance = session?.variance === null || session?.variance === undefined ? null : Number(session.variance);
  const filteredHistory = history.filter(h => {
    const matchFrom = !fromDate || h.business_date >= fromDate;
    const matchTo = !toDate || h.business_date <= toDate;
    const matchStatus = statusFilter === "all" || (statusFilter === "open" ? !h.closed_at : !!h.closed_at);
    return matchFrom && matchTo && matchStatus;
  });

  return <div className="cash-closing-workspace">
    {error && <div className="staff-alert error">{error}</div>}
    {notice && <div className="staff-alert success">{notice}</div>}
    {loading ? <section className="panel cash-state-panel">Loading cash register…</section> : !session || (!isOpen && !closedToday) ? <section className="panel cash-open-panel">
      <div className="cash-panel-heading"><span className="cash-panel-icon"><Wallet size={22} /></span><div><h2>Open today's cash register</h2><p>Enter the starting cash float in the drawer before accepting orders.</p></div></div>
      <form className="cash-open-form" onSubmit={openRegister}>
        <label>Opening cash balance (LKR)<input required inputMode="decimal" pattern="[0-9]+(\.[0-9]{1,2})?" value={openingCash} onChange={e => setOpeningCash(e.target.value)} placeholder="e.g. 5000.00" /></label>
        <button className="primary-button" disabled={busy}>{busy ? "Opening…" : "Open cash register"}</button>
      </form>
      <small className="bill-footnote">Business date: {today} (Sri Lanka time). Only one cash register session is allowed per business day.</small>
    </section> : isOpen ? <>
      <section className="cash-session-banner">
        <div><span className="cash-live-dot" /> REGISTER OPEN <b>{session.business_date}</b><small>Opened by {session.opened_by} · {formatColomboDateTime(session.opened_at)}</small></div>
        <button className="text-button" onClick={() => void refresh()} disabled={busy}>Refresh ↻</button>
      </section>
      <section className="cash-totals-grid">
        <article><span>Opening cash (Cash In)</span><b>Rs. {formatMoney(session.opening_cash)}</b></article>
        <article><span>Cash sales</span><b className="cash-positive">+ Rs. {formatMoney(session.cash_sales)}</b></article>
        <article><span>Cash expenses</span><b className="cash-negative">− Rs. {formatMoney(session.cash_expenses)}</b></article>
        <article className="cash-expected"><span>Expected drawer cash</span><b>Rs. {formatMoney(session.expected_closing_cash)}</b></article>
      </section>
      <section className="panel cash-close-panel">
        <div className="panel-heading"><div><h2>Close cash register</h2><p>Count the physical cash in the drawer, then compare it with the expected balance.</p></div></div>
        <form className="cash-close-form" onSubmit={closeRegister}>
          <label>Actual cash counted (LKR)<input required inputMode="decimal" pattern="[0-9]+(\.[0-9]{1,2})?" value={actualCash} onChange={e => setActualCash(e.target.value)} placeholder="Enter counted cash" /></label>
          <div className="cash-preview-variance"><span>Estimated variance</span><b className={actualCash.trim() && Number(actualCash) >= 0 ? (Number(actualCash) - Number(session.expected_closing_cash) < 0 ? "cash-negative" : "cash-positive") : ""}>Rs. {formatMoney((Number(actualCash) || 0) - Number(session.expected_closing_cash))}</b></div>
          <button className="primary-button" disabled={busy}>{busy ? "Closing…" : "Confirm daily closing"}</button>
        </form>
        <small className="bill-footnote">A positive variance means extra cash; a negative variance means a shortage. Closing is final for this business date.</small>
      </section>
    </> : <section className="panel cash-closed-panel">
      <div className="cash-panel-heading"><span className="cash-panel-icon"><ReceiptText size={22} /></span><div><h2>Cash register closed</h2><p>Business date {session.business_date} · Closed by {session.closed_by || "Staff"} at {session.closed_at ? formatColomboDateTime(session.closed_at) : "—"}</p></div><span className="cash-closed-tag">CLOSED</span></div>
      <section className="cash-totals-grid">
        <article><span>Opening cash (Cash In)</span><b>Rs. {formatMoney(session.opening_cash)}</b></article>
        <article><span>Cash sales</span><b className="cash-positive">+ Rs. {formatMoney(session.cash_sales)}</b></article>
        <article><span>Cash expenses</span><b className="cash-negative">− Rs. {formatMoney(session.cash_expenses)}</b></article>
        <article><span>Expected cash</span><b>Rs. {formatMoney(session.expected_closing_cash)}</b></article>
        <article><span>Actual cash counted</span><b>Rs. {formatMoney(session.actual_closing_cash || "0")}</b></article>
        <article className="cash-expected"><span>Variance</span><b className={variance !== null && variance < 0 ? "cash-negative" : "cash-positive"}>{variance === null ? "—" : (variance > 0 ? "+ " : "") + (variance < 0 ? "− " : "") + "Rs. " + formatMoney(Math.abs(variance))}</b></article>
      </section>
      <small className="bill-footnote">This business day is closed. A new register session can be opened on the next business day.</small>
    </section>}

    <section className="panel reports-cash-panel">
      <div className="panel-heading"><div><h2>Cash register history</h2><p>Filter past opening cash, sales, expenses, and closings.</p></div><span className="period-tag">{filteredHistory.length} SESSIONS</span></div>
      <div className="filter-bar">
        <label>Status<select value={statusFilter} onChange={e => setStatusFilter(e.target.value)}><option value="all">All</option><option value="open">Open</option><option value="closed">Closed</option></select></label>
        <label>From<input type="date" value={fromDate} onChange={e => setFromDate(e.target.value)} /></label>
        <label>To<input type="date" value={toDate} onChange={e => setToDate(e.target.value)} /></label>
        <button className="filter-button" onClick={() => { setFromDate(""); setToDate(""); setStatusFilter("all"); }}>Clear</button>
      </div>
      {filteredHistory.length === 0 ? <div className="staff-empty">No cash sessions match these filters.</div> :
        <div className="bill-history-table-wrap"><table className="bill-history-table reports-cash-table"><thead><tr><th>BUSINESS DATE</th><th>OPENED BY</th><th>OPENING CASH</th><th>CASH SALES</th><th>CASH EXPENSES</th><th>EXPECTED</th><th>ACTUAL</th><th>VARIANCE</th><th>STATUS</th></tr></thead><tbody>{filteredHistory.map(h => <tr key={h.id}><td><b>{h.business_date}</b><small>{formatColomboDateTime(h.opened_at)}</small></td><td>{h.opened_by}</td><td>Rs. {formatMoney(h.opening_cash)}</td><td className="cash-positive">Rs. {formatMoney(h.cash_sales)}</td><td className="cash-negative">Rs. {formatMoney(h.cash_expenses)}</td><td>Rs. {formatMoney(h.expected_closing_cash)}</td><td>{h.actual_closing_cash === null ? "—" : "Rs. " + formatMoney(h.actual_closing_cash)}</td><td><strong className={Number(h.variance || 0) < 0 ? "cash-negative" : "cash-positive"}>{h.variance === null ? "—" : "Rs. " + formatMoney(h.variance)}</strong></td><td>{h.closed_at ? "Closed" : "Open"}</td></tr>)}</tbody></table></div>}
    </section>
  </div>;
}


type ReportOrderPayment = {
  bill_number: number; order_number: number; paid_at: string; order_type: string;
  customer_name: string | null; items_summary: string; subtotal: string;
  total_amount: string; amount_received: string; change_given: string;
  payment_method: string; cashier_name: string;
};
type ReportExpenseDetail = {
  expense_number: number; recorded_at: string; category: string; description: string;
  method: string; amount: string; status: string; receipt_reference: string | null;
  recorded_by: string; cancellation_reason: string | null;
};
type ReportCashSession = {
  business_date: string; opening_cash: string; cash_sales: string; cash_expenses: string;
  expected_closing_cash: string | null; actual_closing_cash: string | null; variance: string | null;
  closed_at: string | null; opened_by?: string; opened_at?: string; closed_by?: string | null;
};
type ReportData = {
  restaurant_name?: string; generated_at?: string;
  from: string; to: string; timezone: string;
  filters?: { order_type: string; payment_method: string; expense_category: string };
  summary: { sales: string; bill_count: number; average_bill: string; expenses: string; sales_less_expenses: string; cash_in_opening?: string };
  daily: { date: string; sales: string; bills: number; expenses?: string }[];
  payment_breakdown: { method: string; amount: string; transactions: number }[];
  service_breakdown: { service: string; amount: string; bills: number }[];
  expense_breakdown: { category: string; amount: string; records: number }[];
  cash_sessions: ReportCashSession[];
  order_payments?: ReportOrderPayment[];
  expenses_detail?: ReportExpenseDetail[];
  profit_note: string;
};

function AnalyticsGraphs({ data }: { data: ReportData }) {
  const dailyPoints = data.daily.slice(-14);
  const maxBar = Math.max(
    1,
    ...dailyPoints.map(d => Math.max(Number(d.sales || 0), Number(d.expenses || 0)))
  );
  const cashIn = Number(data.summary.cash_in_opening || 0);
  const sales = Number(data.summary.sales || 0);
  const expenses = Number(data.summary.expenses || 0);
  const netCash = cashIn + sales - expenses;
  const maxFlow = Math.max(1, cashIn, sales, expenses, Math.abs(netCash));

  const svgWidth = Math.max(460, dailyPoints.length * 58 + 70);
  const chartHeight = 180;
  const topPad = 18;
  const bottomPad = 36;
  const plotHeight = chartHeight - topPad - bottomPad;

  return (
    <div className="analytics-graphs-grid">
      <section className="panel analytics-card">
        <div className="panel-heading">
          <div><h2><BarChart3 size={15} /> Sales vs Expenses Graph</h2><p>Daily comparison across the selected period (LKR)</p></div>
          <div className="analytics-legend">
            <span><i className="dot-sales" /> Sales</span>
            <span><i className="dot-expenses" /> Expenses</span>
          </div>
        </div>
        {dailyPoints.length === 0 ? <div className="staff-empty">No sales or expense records in this period to plot.</div> : (
          <div className="analytics-svg-scroll">
            <svg viewBox={`0 0 ${svgWidth} ${chartHeight}`} className="analytics-svg" role="img" aria-label="Daily sales and expenses bar chart">
              {[0, 0.25, 0.5, 0.75, 1].map(ratio => {
                const y = topPad + plotHeight * (1 - ratio);
                return (
                  <g key={ratio}>
                    <line x1={48} y1={y} x2={svgWidth - 12} y2={y} stroke="#2c2c34" strokeDasharray="3 3" />
                    <text x={42} y={y + 3} textAnchor="end" fill="#85838d" fontSize="9">
                      {Math.round(maxBar * ratio).toLocaleString("en-LK")}
                    </text>
                  </g>
                );
              })}
              {dailyPoints.map((d, idx) => {
                const xBase = 62 + idx * 58;
                const sVal = Number(d.sales || 0);
                const eVal = Number(d.expenses || 0);
                const sH = Math.max(sVal > 0 ? 3 : 0, (sVal / maxBar) * plotHeight);
                const eH = Math.max(eVal > 0 ? 3 : 0, (eVal / maxBar) * plotHeight);
                const shortDate = d.date.slice(5);
                return (
                  <g key={d.date}>
                    <rect x={xBase} y={topPad + plotHeight - sH} width={17} height={sH} rx={3} fill="#e65349">
                      <title>{`${d.date} Sales: Rs. ${formatMoney(sVal)} (${d.bills} bills)`}</title>
                    </rect>
                    <rect x={xBase + 20} y={topPad + plotHeight - eH} width={17} height={eH} rx={3} fill="#e6b85c">
                      <title>{`${d.date} Expenses: Rs. ${formatMoney(eVal)}`}</title>
                    </rect>
                    <text x={xBase + 18} y={chartHeight - 14} textAnchor="middle" fill="#a5a3ac" fontSize="9">{shortDate}</text>
                  </g>
                );
              })}
            </svg>
          </div>
        )}
      </section>

      <section className="panel analytics-card">
        <div className="panel-heading">
          <div><h2>Cash Flow & Net Analysis</h2><p>Opening Cash In, Sales, Expenses, and Net Cash</p></div>
          <span className="period-tag">LIVE METRICS</span>
        </div>
        <div className="cashflow-bars">
          {[
            { label: "Cash In (Opening)", value: cashIn, cls: "bar-blue" },
            { label: "Paid Sales", value: sales, cls: "bar-green" },
            { label: "Recorded Expenses", value: expenses, cls: "bar-red" },
            { label: "Net Cash Position", value: netCash, cls: netCash >= 0 ? "bar-gold" : "bar-red" }
          ].map(item => (
            <div className="cashflow-row" key={item.label}>
              <div className="cashflow-label"><span>{item.label}</span><b>Rs. {formatMoney(item.value)}</b></div>
              <div className="cashflow-track"><i className={item.cls} style={{ width: `${Math.min(100, Math.max(item.value !== 0 ? 4 : 0, (Math.abs(item.value) / maxFlow) * 100))}%` }} /></div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}


function Reports({ token }: { token: string }) {
  const today = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Colombo" });
  const [from, setFrom] = useState(today);
  const [to, setTo] = useState(today);
  const [orderType, setOrderType] = useState("all");
  const [paymentMethod, setPaymentMethod] = useState("all");
  const [expenseCategory, setExpenseCategory] = useState("all");
  const [expenseCategories, setExpenseCategories] = useState<ExpenseCategory[]>([]);
  const [data, setData] = useState<ReportData | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const dateLabel = (value: string) => new Date(value + "T00:00:00").toLocaleDateString("en-LK", { day: "2-digit", month: "short", year: "numeric" });

  useEffect(() => {
    void apiRequest<ExpenseCategory[]>("/api/v1/expense-categories", undefined, token)
      .then(setExpenseCategories)
      .catch(() => {});
  }, [token]);

  async function loadReport(start = from, end = to, ot = orderType, pm = paymentMethod, ec = expenseCategory) {
    if (!start || !end || start > end) { setError("Choose a valid date range. The start date must not be after the end date."); return; }
    setLoading(true); setError(""); setNotice("");
    try {
      const qs = new URLSearchParams({ from: start, to: end, order_type: ot, payment_method: pm, expense_category: ec });
      const result = await apiRequest<ReportData>("/api/v1/reports?" + qs.toString(), undefined, token);
      setData(result);
    } catch (e) { setError(e instanceof Error ? e.message : "Unable to load reports."); }
    finally { setLoading(false); }
  }
  useEffect(() => { void loadReport(today, today, "all", "all", "all"); }, [token]);

  function setPeriod(period: "today" | "week" | "month") {
    const d = new Date(today + "T00:00:00");
    if (period === "week") { const day = (d.getDay() + 6) % 7; d.setDate(d.getDate() - day); }
    if (period === "month") d.setDate(1);
    const start = d.toLocaleDateString("en-CA");
    setFrom(start); setTo(today); void loadReport(start, today, orderType, paymentMethod, expenseCategory);
  }

  function exportCsv() {
    if (!data) return;
    const restName = data.restaurant_name || "F DORA Restaurant";
    const genAt = data.generated_at || formatColomboDateTime(new Date().toISOString());
    const rows: string[][] = [
      [restName + " - Complete Financial Report"],
      ["Generated Date & Time", genAt],
      ["Report Period", `${data.from} to ${data.to}`],
      ["Timezone", data.timezone],
      ["Filters", `Service=${data.filters?.order_type || "all"}, Payment=${data.filters?.payment_method || "all"}, Expense Category=${data.filters?.expense_category || "all"}`],
      [],
      ["SUMMARY"], ["Metric", "Value"],
      ["Today / Period Cash In (Opening Float LKR)", data.summary.cash_in_opening || "0.00"],
      ["Total Paid Sales (LKR)", data.summary.sales],
      ["Paid Bills", String(data.summary.bill_count)],
      ["Average Bill (LKR)", data.summary.average_bill],
      ["Recorded Expenses (LKR)", data.summary.expenses],
      ["Sales Less Expenses (LKR)", data.summary.sales_less_expenses], [],
      ["CASH IN & CLOSING HISTORY"],
      ["Business Date", "Opened At", "Opened By", "Opening Cash (Cash In)", "Cash Sales", "Cash Expenses", "Expected", "Actual", "Variance", "Closed By", "Closed At"],
      ...data.cash_sessions.map(x => [x.business_date, x.opened_at || "", x.opened_by || "", x.opening_cash, x.cash_sales, x.cash_expenses, x.expected_closing_cash || "", x.actual_closing_cash || "", x.variance || "", x.closed_by || "", x.closed_at || ""]), [],
      ["ORDER PAYMENTS DETAIL"],
      ["Bill #", "Order #", "Date & Time", "Order Type", "Customer Name", "Items", "Subtotal (LKR)", "Total Paid (LKR)", "Received (LKR)", "Change (LKR)", "Method", "Cashier"],
      ...(data.order_payments || []).map(p => [String(p.bill_number), String(p.order_number), p.paid_at, p.order_type, p.customer_name || "Guest", p.items_summary, p.subtotal, p.total_amount, p.amount_received, p.change_given, p.payment_method, p.cashier_name]), [],
      ["EXPENSES DETAIL"],
      ["Expense #", "Date & Time", "Category", "Description", "Method", "Amount (LKR)", "Status", "Receipt Ref", "Recorded By", "Cancellation Reason"],
      ...(data.expenses_detail || []).map(e => [String(e.expense_number), e.recorded_at, e.category, e.description, e.method, e.amount, e.status, e.receipt_reference || "", e.recorded_by, e.cancellation_reason || ""]), [],
      ["Note", data.profit_note]
    ];
    const csvCell = (value: unknown) => {
      let text = String(value ?? "");
      if (/^[\s]*[=+\-@]/.test(text)) text = "'" + text;
      return '"' + text.replace(/"/g, '""') + '"';
    };
    const csv = rows.map(row => row.map(csvCell).join(",")).join("\r\n");
    const blob = new Blob(["\uFEFF", csv], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob); const link = document.createElement("a");
    link.href = url; link.download = "fdora-report-" + data.from + "-to-" + data.to + ".csv"; link.click(); URL.revokeObjectURL(url);
    setNotice("Detailed CSV report exported.");
  }

  function exportXlsx() {
    if (!data) return;
    const workbook = XLSX.utils.book_new();
    const restName = data.restaurant_name || "F DORA Restaurant";
    const genAt = data.generated_at || formatColomboDateTime(new Date().toISOString());
    const filterDesc = `Service: ${data.filters?.order_type || "all"} | Method: ${data.filters?.payment_method || "all"} | Expense Category: ${data.filters?.expense_category || "all"}`;
    const metaRows: (string | number)[][] = [
      [restName + " — Complete Financial & POS Report"],
      ["Report Period", `${data.from} to ${data.to}`, "Timezone", data.timezone],
      ["Generated Date & Time", genAt, "Filters", filterDesc],
      []
    ];
    const addSheet = (name: string, rows: (string | number)[][]) => {
      const allRows = [...metaRows, ...rows];
      const sheet = XLSX.utils.aoa_to_sheet(allRows);
      const colCount = Math.max(1, ...allRows.map(r => r.length));
      sheet["!cols"] = Array.from({ length: colCount }, (_, colIdx) => {
        const maxLen = Math.max(12, ...allRows.map(r => String(r[colIdx] ?? "").length));
        return { wch: Math.min(48, maxLen + 3) };
      });
      XLSX.utils.book_append_sheet(workbook, sheet, name);
    };
    addSheet("Summary", [
      ["Metric", "Value"],
      ["Cash In / Opening Float (LKR)", Number(data.summary.cash_in_opening || 0)],
      ["Total Paid Sales (LKR)", Number(data.summary.sales)],
      ["Paid Bills", data.summary.bill_count],
      ["Average Bill (LKR)", Number(data.summary.average_bill)],
      ["Recorded Expenses (LKR)", Number(data.summary.expenses)],
      ["Sales Less Expenses (LKR)", Number(data.summary.sales_less_expenses)],
      [],
      ["Note", data.profit_note]
    ]);
    addSheet("Cash In & Closing", [
      ["Business Date", "Opened At", "Opened By", "Opening Cash / Cash In (LKR)", "Cash Sales (LKR)", "Cash Expenses (LKR)", "Expected Closing (LKR)", "Actual Closing (LKR)", "Variance (LKR)", "Closed By", "Closed At"],
      ...data.cash_sessions.map(x => [
        x.business_date, x.opened_at || "", x.opened_by || "", Number(x.opening_cash), Number(x.cash_sales), Number(x.cash_expenses),
        x.expected_closing_cash === null ? "" : Number(x.expected_closing_cash),
        x.actual_closing_cash === null ? "" : Number(x.actual_closing_cash),
        x.variance === null ? "" : Number(x.variance), x.closed_by || "", x.closed_at || ""
      ])
    ]);
    addSheet("Order Payments", [
      ["Bill No.", "Order No.", "Date", "Time", "Service Type", "Customer Name", "Payment Mode", "Items Ordered", "Subtotal (LKR)", "Total Bill (LKR)", "Given Money (LKR)", "Balance / Change (LKR)", "Cashier"],
      ...(data.order_payments || []).map(p => {
        const parts = (p.paid_at || "").split(" ");
        return [
          `FD-${String(p.bill_number).padStart(4, "0")}`,
          `#${p.order_number}`,
          parts[0] || p.paid_at,
          parts[1] || "",
          p.order_type === "dine_in" ? "Dine In" : "Takeaway",
          p.customer_name || (p.order_type === "dine_in" ? "Dine In Guest" : "Takeaway Guest"),
          p.payment_method.replace(/_/g, " ").toUpperCase(),
          p.items_summary,
          Number(p.subtotal),
          Number(p.total_amount),
          Number(p.amount_received),
          Number(p.change_given),
          p.cashier_name
        ];
      })
    ]);
    addSheet("Expenses Detail", [
      ["Expense #", "Date & Time", "Category", "Description", "Method", "Amount (LKR)", "Status", "Receipt Ref", "Recorded By", "Cancellation Reason"],
      ...(data.expenses_detail || []).map(e => [
        e.expense_number, e.recorded_at, e.category, e.description, e.method,
        Number(e.amount), e.status, e.receipt_reference || "", e.recorded_by, e.cancellation_reason || ""
      ])
    ]);
    addSheet("Daily Sales & Exp", [
      ["Date", "Sales (LKR)", "Bills", "Expenses (LKR)"],
      ...data.daily.map(x => [x.date, Number(x.sales), x.bills, Number(x.expenses || 0)])
    ]);
    addSheet("Payments Summary", [["Method", "Amount (LKR)", "Transactions"], ...data.payment_breakdown.map(x => [x.method, Number(x.amount), x.transactions])]);
    addSheet("Service Summary", [["Service", "Amount (LKR)", "Bills"], ...data.service_breakdown.map(x => [x.service, Number(x.amount), x.bills])]);
    addSheet("Expense Categories", [["Category", "Amount (LKR)", "Records"], ...data.expense_breakdown.map(x => [x.category, Number(x.amount), x.records])]);
    XLSX.writeFile(workbook, `fdora-report-${data.from}-to-${data.to}.xlsx`);
    setNotice("Complete Excel workbook exported with Cash In, Order Payments, Expenses, Date/Time, and Restaurant Name.");
  }

  const maxDaily = Math.max(1, ...(data?.daily.map(x => Number(x.sales)) || []));
  return <div className="reports-workspace">
    <section className="panel reports-filter">
      <div className="reports-heading"><div><h2>Financial reports & analytics</h2><p>Filter sales, order payments, expenses, cash-in, and download full Excel reports.</p></div><CalendarDays size={22} /></div>
      <div className="reports-periods">
        <button type="button" onClick={() => setPeriod("today")}>Today</button>
        <button type="button" onClick={() => setPeriod("week")}>This week</button>
        <button type="button" onClick={() => setPeriod("month")}>This month</button>
      </div>
      <form className="reports-date-form reports-filter-grid" onSubmit={e => { e.preventDefault(); void loadReport(); }}>
        <label>From date<input type="date" value={from} max={today} onChange={e => setFrom(e.target.value)} /></label>
        <label>To date<input type="date" value={to} min={from} max={today} onChange={e => setTo(e.target.value)} /></label>
        <label>Order type<select value={orderType} onChange={e => setOrderType(e.target.value)}><option value="all">All types</option><option value="dine_in">Dine In</option><option value="takeaway">Takeaway</option></select></label>
        <label>Payment method<select value={paymentMethod} onChange={e => setPaymentMethod(e.target.value)}><option value="all">All methods</option><option value="cash">Cash</option><option value="card">Card</option><option value="bank_transfer">Bank transfer</option><option value="other">Other</option></select></label>
        <label>Expense category<select value={expenseCategory} onChange={e => setExpenseCategory(e.target.value)}><option value="all">All categories</option>{expenseCategories.map(c => <option key={c.id} value={c.name}>{c.name}</option>)}</select></label>
        <button className="primary-button" disabled={loading}><Filter size={14} /> {loading ? "Loading…" : "Apply filters"}</button>
      </form>
      <div className="reports-export-actions">
        <button className="staff-quiet-button" onClick={exportCsv} disabled={!data}><Download size={14} /> Export CSV</button>
        <button className="primary-button" onClick={exportXlsx} disabled={!data}><Download size={14} /> Export Complete Excel (.xlsx)</button>
        <button className="staff-quiet-button" onClick={() => window.print()} disabled={!data}><Printer size={14} /> Print / Save PDF</button>
      </div>
      <small className="bill-footnote">Includes Restaurant Name, Date & Time (Asia/Colombo), Cash In, Order Payments, and Expenses.</small>
    </section>
    {error && <div className="staff-alert error">{error}</div>}
    {notice && <div className="staff-alert success">{notice}</div>}
    {!data && !loading ? <section className="panel staff-empty">Select a date range to view reports.</section> : null}
    {data && <>
      <div className="reports-range-label">{(data.restaurant_name || "F DORA").toUpperCase()} · {dateLabel(data.from)} — {dateLabel(data.to)} · GENERATED {data.generated_at || today}</div>
      <section className="reports-kpis reports-kpis-five">
        <article><span>Cash In (Opening float)</span><b>Rs. {formatMoney(data.summary.cash_in_opening || "0")}</b><small>{data.cash_sessions.length} register session(s)</small></article>
        <article><span>Total paid sales</span><b>Rs. {formatMoney(data.summary.sales)}</b><small>{data.summary.bill_count} paid bills</small></article>
        <article><span>Average bill value</span><b>Rs. {formatMoney(data.summary.average_bill)}</b><small>Per paid bill</small></article>
        <article><span>Recorded expenses</span><b>Rs. {formatMoney(data.summary.expenses)}</b><small>Active expense records</small></article>
        <article className="reports-balance"><span>Sales less expenses</span><b>Rs. {formatMoney(data.summary.sales_less_expenses)}</b><small>Operating estimate only</small></article>
      </section>

      <AnalyticsGraphs data={data} />

      <div className="reports-two-column">
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Daily sales</h2><p>Paid bill totals by Sri Lankan business date</p></div></div>
          {data.daily.length === 0 ? <div className="staff-empty">No paid sales in this period.</div> : <div className="reports-bars">{data.daily.map(day => <div className="reports-bar-row" key={day.date}><span>{dateLabel(day.date)}</span><div><i style={{ width: Math.max(2, Number(day.sales) / maxDaily * 100) + "%" }} /></div><b>Rs. {formatMoney(day.sales)}</b><small>{day.bills} bills · Exp Rs. {formatMoney(day.expenses || "0")}</small></div>)}</div>}
        </section>
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Payment methods</h2><p>Collected payments by method</p></div></div>
          {data.payment_breakdown.length === 0 ? <div className="staff-empty">No payment records.</div> : <div className="reports-breakdown">{data.payment_breakdown.map(x => <div key={x.method}><span>{x.method.replace("_", " ")}</span><b>Rs. {formatMoney(x.amount)}</b><small>{x.transactions} transactions</small></div>)}</div>}
        </section>
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Dine-in vs takeaway</h2><p>Sales split by service type</p></div></div>
          {data.service_breakdown.length === 0 ? <div className="staff-empty">No service sales.</div> : <div className="reports-breakdown">{data.service_breakdown.map(x => <div key={x.service}><span>{x.service.replace("_", " ")}</span><b>Rs. {formatMoney(x.amount)}</b><small>{x.bills} bills</small></div>)}</div>}
        </section>
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Expenses by category</h2><p>Cancelled expenses are excluded</p></div></div>
          {data.expense_breakdown.length === 0 ? <div className="staff-empty">No active expenses.</div> : <div className="reports-breakdown">{data.expense_breakdown.map(x => <div key={x.category}><span>{x.category}</span><b>Rs. {formatMoney(x.amount)}</b><small>{x.records} records</small></div>)}</div>}
        </section>
      </div>

      <section className="panel reports-cash-panel">
        <div className="panel-heading"><div><h2>Order payments detail</h2><p>Every matching paid order in the selected range</p></div><span className="period-tag">{data.order_payments?.length || 0} ORDERS</span></div>
        {!data.order_payments || data.order_payments.length === 0 ? <div className="staff-empty">No matching order payments.</div> :
          <div className="bill-history-table-wrap"><table className="bill-history-table reports-cash-table"><thead><tr><th>BILL #</th><th>ORDER #</th><th>DATE & TIME</th><th>TYPE / GUEST</th><th>ITEMS</th><th>TOTAL</th><th>METHOD</th><th>CASHIER</th></tr></thead><tbody>{data.order_payments.map(p => <tr key={p.bill_number}><td><b>#{p.bill_number}</b></td><td>#{p.order_number}</td><td>{p.paid_at}</td><td>{p.order_type === "dine_in" ? "Dine In" : "Takeaway"}<small>{p.customer_name || "Guest"}</small></td><td className="item-summary">{p.items_summary}</td><td><strong>Rs. {formatMoney(p.total_amount)}</strong></td><td><span className="history-paid-tag">{p.payment_method.replace("_", " ")}</span></td><td>{p.cashier_name}</td></tr>)}</tbody></table></div>}
      </section>

      <section className="panel reports-cash-panel">
        <div className="panel-heading"><div><h2>Cash closing & cash-in history</h2><p>Daily opening float, cash sales, cash expenses, and drawer variance</p></div></div>
        {data.cash_sessions.length === 0 ? <div className="staff-empty">No cash register sessions in this period.</div> : <div className="bill-history-table-wrap"><table className="bill-history-table reports-cash-table"><thead><tr><th>BUSINESS DATE</th><th>OPENING (CASH IN)</th><th>CASH SALES</th><th>CASH EXPENSES</th><th>EXPECTED</th><th>ACTUAL</th><th>VARIANCE</th><th>STATUS</th></tr></thead><tbody>{data.cash_sessions.map((x, i) => <tr key={x.business_date + "-" + i}><td><b>{x.business_date}</b></td><td>Rs. {formatMoney(x.opening_cash)}</td><td>Rs. {formatMoney(x.cash_sales)}</td><td>Rs. {formatMoney(x.cash_expenses)}</td><td>Rs. {formatMoney(x.expected_closing_cash || "0")}</td><td>{x.actual_closing_cash === null ? "—" : "Rs. " + formatMoney(x.actual_closing_cash)}</td><td><strong className={Number(x.variance || 0) < 0 ? "cash-negative" : "cash-positive"}>{x.variance === null ? "—" : "Rs. " + formatMoney(x.variance)}</strong></td><td>{x.closed_at ? "Closed" : "Open"}</td></tr>)}</tbody></table></div>}
      </section>
      <p className="reports-disclaimer">{data.profit_note}</p>
    </>}
  </div>;
}


type RestaurantProfile = { restaurant_name: string; address: string; phone: string; email: string; receipt_footer: string; updated_at: string };
type EmailDeliverySettings = { enabled: boolean; recipient_email: string; send_time: string; timezone_name: string; smtp_host: string; smtp_port: number; smtp_username: string; sender_email: string; smtp_security: string; updated_at: string };
type EmailDeliveryJob = { id: string; business_date: string; recipient_email: string; status: string; attempt_count: number; next_attempt_at: string; sent_at: string | null; last_error: string | null; created_at: string };
type BackupResult = { filename: string; path: string; size_bytes: number; created_at_epoch: number };
type SystemDiagnostics = { database_name: string; server_version: string; schema_version: number; api_host: string; backup_available: boolean };

function SettingsWorkspace({ token, username }: { token: string; username: string }) {
  const [profile, setProfile] = useState<RestaurantProfile>({ restaurant_name: "Foodora Restaurant", address: "", phone: "", email: "", receipt_footer: "GOOD FOOD. GOOD MOOD.", updated_at: "" });
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [backingUp, setBackingUp] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [backup, setBackup] = useState<BackupResult | null>(null);
  const [diagnostics, setDiagnostics] = useState<SystemDiagnostics | null>(null);
  const [confirmBackup, setConfirmBackup] = useState(false);
  const [emailSettings, setEmailSettings] = useState<EmailDeliverySettings>({ enabled: false, recipient_email: "", send_time: "20:00", timezone_name: "Asia/Colombo", smtp_host: "", smtp_port: 587, smtp_username: "", sender_email: "", smtp_security: "starttls", updated_at: "" });
  const [emailJobs, setEmailJobs] = useState<EmailDeliveryJob[]>([]);
  const [savingEmail, setSavingEmail] = useState(false);
  const [smtpUnlocked, setSmtpUnlocked] = useState(false);
  const [unlockPassword, setUnlockPassword] = useState("");
  const [unlockingSmtp, setUnlockingSmtp] = useState(false);
  const [smtpPassword, setSmtpPassword] = useState("");
  const [savingSmtp, setSavingSmtp] = useState(false);
  const [testingSmtp, setTestingSmtp] = useState(false);
  const [resetPassword, setResetPassword] = useState("");
  const [resettingData, setResettingData] = useState(false);
  const [resetStatus, setResetStatus] = useState<{ ok: boolean; text: string } | null>(null);
  const moneySize = (bytes: number) => bytes < 1024 * 1024 ? (bytes / 1024).toFixed(1) + " KB" : (bytes / 1024 / 1024).toFixed(2) + " MB";
  useEffect(() => {
    let active = true;
    Promise.all([
      apiRequest<RestaurantProfile>("/api/v1/settings/restaurant", undefined, token),
      apiRequest<SystemDiagnostics>("/api/v1/admin/diagnostics", undefined, token),
      apiRequest<EmailDeliverySettings>("/api/v1/settings/email-delivery", undefined, token),
      apiRequest<EmailDeliveryJob[]>("/api/v1/admin/email-delivery/jobs", undefined, token)
    ]).then(([value, health, emailConfig, jobs]) => { if (active) { setProfile(value); setDiagnostics(health); setEmailSettings(emailConfig); setEmailJobs(jobs); } })
      .catch(e => { if (active) setError(e instanceof Error ? e.message : "Could not load settings or diagnostics."); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [token]);

  async function saveProfile(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setSaving(true); setError(""); setMessage("");
    try {
      const saved = await apiRequest<RestaurantProfile>("/api/v1/settings/restaurant", profile, token, "PATCH");
      setProfile(saved); setMessage("Restaurant profile saved successfully.");
    } catch (e) { setError(e instanceof Error ? e.message : "Could not save restaurant settings."); }
    finally { setSaving(false); }
  }
  async function saveEmailSettings(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setSavingEmail(true); setError(""); setMessage("");
    try {
      const saved = await apiRequest<EmailDeliverySettings>("/api/v1/settings/email-delivery", {
        enabled: emailSettings.enabled,
        recipient_email: emailSettings.recipient_email,
        send_time: emailSettings.send_time
      }, token, "PATCH");
      setEmailSettings(saved); setMessage("Report email ID and schedule time saved.");
    } catch (e) { setError(e instanceof Error ? e.message : "Could not save report email settings."); }
    finally { setSavingEmail(false); }
  }
  async function unlockSmtp(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setUnlockingSmtp(true); setError(""); setMessage("");
    try {
      await apiRequest<AuthResult>("/api/v1/auth/login", { username, password: unlockPassword });
      setSmtpUnlocked(true); setUnlockPassword(""); setMessage("SMTP settings unlocked.");
    } catch {
      setError("Incorrect login password. Could not unlock SMTP settings.");
    } finally { setUnlockingSmtp(false); }
  }
  async function saveSmtpSettings(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setSavingSmtp(true); setError(""); setMessage("");
    try {
      const saved = await apiRequest<EmailDeliverySettings>("/api/v1/settings/email-delivery", {
        enabled: emailSettings.enabled,
        recipient_email: emailSettings.recipient_email,
        send_time: emailSettings.send_time,
        smtp_host: emailSettings.smtp_host,
        smtp_port: Number(emailSettings.smtp_port) || 587,
        smtp_security: emailSettings.smtp_security,
        smtp_username: emailSettings.smtp_username,
        sender_email: emailSettings.sender_email
      }, token, "PATCH");
      setEmailSettings(saved);
      if (smtpPassword.trim()) {
        const core = tauriCore();
        if (!core) throw new Error("SMTP password can only be saved in the Windows desktop app.");
        await core.invoke("save_smtp_credential", { password: smtpPassword.trim() });
        setSmtpPassword("");
      }
      setMessage("SMTP settings saved.");
    } catch (e) { setError(e instanceof Error ? e.message : "Could not save SMTP settings."); }
    finally { setSavingSmtp(false); }
  }
  async function testSmtp() {
    setTestingSmtp(true); setError(""); setMessage("");
    try {
      const core = tauriCore();
      if (!core) throw new Error("SMTP test can only be run in the Windows desktop app.");
      const result = await core.invoke<string>("test_smtp_connection");
      setMessage(result || "Test email sent successfully.");
    } catch (e) { setError(e instanceof Error ? e.message : "SMTP test failed."); }
    finally { setTestingSmtp(false); }
  }
  async function createBackup() {
    setBackingUp(true); setError(""); setMessage(""); setConfirmBackup(false);
    try {
      const result = await apiRequest<BackupResult>("/api/v1/admin/backups", {}, token);
      setBackup(result); setMessage("Database backup created and saved successfully.");
    } catch (e) { setError(e instanceof Error ? e.message : "Backup failed. Check disk permissions for your Documents folder."); }
    finally { setBackingUp(false); }
  }
  return <div className="settings-workspace">
    {error && <div className="staff-alert error">{error}</div>}
    {message && <div className="staff-alert success">{message}</div>}
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Restaurant & Bill Setup</h2><p>Customize your restaurant details and preview the exact B&W bill format in real time.</p></div><Settings size={20} /></div>
      {loading ? <div className="staff-empty">Loading restaurant settings…</div> : (
        <div className="settings-bill-grid">
          <form className="settings-form" onSubmit={saveProfile}>
            <label>Restaurant name<input required maxLength={120} value={profile.restaurant_name} onChange={e => setProfile({ ...profile, restaurant_name: e.target.value })} placeholder="Foodora Restaurant" /></label>
            <label>Contact number<input maxLength={40} value={profile.phone} onChange={e => setProfile({ ...profile, phone: e.target.value })} placeholder="+94 …" /></label>
            <label>Email address<input type="email" maxLength={254} value={profile.email} onChange={e => setProfile({ ...profile, email: e.target.value })} placeholder="restaurant@example.com" /></label>
            <label className="settings-wide">Restaurant address<textarea maxLength={500} rows={2} value={profile.address} onChange={e => setProfile({ ...profile, address: e.target.value })} placeholder="Street, town, Sri Lanka" /></label>
            <label className="settings-wide">Bill tagline / footer<textarea maxLength={300} rows={2} value={profile.receipt_footer} onChange={e => setProfile({ ...profile, receipt_footer: e.target.value })} placeholder="GOOD FOOD. GOOD MOOD." /></label>
            <div className="settings-form-actions"><small>Last updated: {profile.updated_at ? new Date(profile.updated_at).toLocaleString("en-LK") : "Not yet updated"}</small><button className="primary-button" disabled={saving}>{saving ? "Saving…" : "Save restaurant & bill setup"}</button></div>
          </form>
          <div className="settings-bill-preview">
            <span className="period-tag">LIVE BILL FORMAT PREVIEW</span>
            <ReceiptCard
              receipt={{
                bill_number: 1,
                order_number: 1,
                order_type: "dine_in",
                customer_name: "Dine In Guest",
                paid_at: new Date().toISOString(),
                cashier_name: "Restaurant Owner",
                subtotal: "1000.00",
                total_amount: "1000.00",
                amount_received: "1500.00",
                change_given: "500.00",
                payment_method: "cash",
                restaurant_name: profile.restaurant_name,
                restaurant_address: profile.address,
                restaurant_phone: profile.phone,
                restaurant_email: profile.email,
                receipt_footer: profile.receipt_footer,
                items: [{ product_name: "Sample Dish", quantity: "2", unit_price: "500.00", line_total: "1000.00" }]
              }}
              subtitle="Live Preview · B&W Thermal Format"
            />
          </div>
        </div>
      )}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Report email & schedule</h2><p>Automatically exports Excel reports every day, at month-end, and at year-end (Asia/Colombo).</p></div><Bell size={20} /></div>
      <form className="settings-form" onSubmit={saveEmailSettings}>
        <label>Report email ID(s) (comma-separated for partners)<input type="text" required maxLength={500} value={emailSettings.recipient_email} onChange={e => setEmailSettings({ ...emailSettings, recipient_email: e.target.value })} placeholder="owner@example.com, partner2@example.com, partner3@example.com" /></label>
        <label>When to send daily report
          <select
            value={emailSettings.send_time === "on_close" ? "on_close" : "scheduled"}
            onChange={e => setEmailSettings({ ...emailSettings, send_time: e.target.value === "on_close" ? "on_close" : (emailSettings.send_time === "on_close" ? "20:00" : emailSettings.send_time) })}
          >
            <option value="scheduled">At scheduled time</option>
            <option value="on_close">When cash register is closed</option>
          </select>
        </label>
        {emailSettings.send_time !== "on_close" && (
          <label>Delivery time<input type="time" required value={emailSettings.send_time} onChange={e => setEmailSettings({ ...emailSettings, send_time: e.target.value })} /></label>
        )}
        <label className="settings-check settings-wide"><input type="checkbox" checked={emailSettings.enabled} onChange={e => setEmailSettings({ ...emailSettings, enabled: e.target.checked })} /> Enable automatic Excel reports (Daily, Month-end & Year-end)</label>
        <div className="settings-form-actions"><small>Schedule timezone: {emailSettings.timezone_name}</small><button className="primary-button" disabled={savingEmail}>{savingEmail ? "Saving…" : "Save email & time"}</button></div>
      </form>
      <div className="panel-heading" style={{ marginTop: 18 }}>
        <div><h3>Advanced SMTP settings</h3><p>{smtpUnlocked ? "Configure your Gmail/SMTP server and App Password." : "Locked. Unlock with your owner login password to configure SMTP."}</p></div>
        {smtpUnlocked ? <button type="button" className="secondary-button" onClick={() => { setSmtpUnlocked(false); setSmtpPassword(""); }}><Lock size={15} /> Lock</button> : <Lock size={18} />}
      </div>
      {!smtpUnlocked ? (
        <form className="settings-form" onSubmit={unlockSmtp}>
          <label>Owner login password<input type="password" required value={unlockPassword} onChange={e => setUnlockPassword(e.target.value)} placeholder="Enter your login password to unlock" /></label>
          <div className="settings-form-actions"><small>Protected by your owner account password.</small><button className="primary-button" disabled={unlockingSmtp}><Unlock size={15} /> {unlockingSmtp ? "Verifying…" : "Unlock SMTP"}</button></div>
        </form>
      ) : (
        <form className="settings-form" onSubmit={saveSmtpSettings}>
          <label>SMTP host<input required maxLength={255} value={emailSettings.smtp_host} onChange={e => setEmailSettings({ ...emailSettings, smtp_host: e.target.value })} placeholder="smtp.gmail.com" /></label>
          <label>SMTP port<input type="number" required min={1} max={65535} value={emailSettings.smtp_port} onChange={e => setEmailSettings({ ...emailSettings, smtp_port: Number(e.target.value) })} placeholder="587" /></label>
          <label>SMTP security<select value={emailSettings.smtp_security} onChange={e => setEmailSettings({ ...emailSettings, smtp_security: e.target.value })}><option value="starttls">STARTTLS (587)</option><option value="tls">TLS / SSL (465)</option><option value="none">None</option></select></label>
          <label>SMTP username<input required maxLength={254} value={emailSettings.smtp_username} onChange={e => setEmailSettings({ ...emailSettings, smtp_username: e.target.value })} placeholder="yourname@gmail.com" /></label>
          <label>Sender email<input type="email" required maxLength={254} value={emailSettings.sender_email} onChange={e => setEmailSettings({ ...emailSettings, sender_email: e.target.value })} placeholder="yourname@gmail.com" /></label>
          <label>SMTP App Password<input type="password" value={smtpPassword} onChange={e => setSmtpPassword(e.target.value)} placeholder="16-char App Password (leave blank to keep)" /></label>
          <div className="settings-form-actions">
            <button type="button" className="secondary-button" disabled={testingSmtp} onClick={testSmtp}>{testingSmtp ? "Sending test…" : "Send test email"}</button>
            <button className="primary-button" disabled={savingSmtp}>{savingSmtp ? "Saving…" : "Save SMTP settings"}</button>
          </div>
        </form>
      )}
      <div className="panel-heading" style={{ marginTop: 18 }}><div><h3>Recent delivery history</h3><p>Latest 50 queued report jobs.</p></div></div>
      {emailJobs.length === 0 ? <div className="staff-empty">No report delivery jobs yet.</div> : <div className="staff-table-wrap"><table className="staff-table"><thead><tr><th>Business date</th><th>Recipient</th><th>Status</th><th>Attempts</th><th>Last error</th></tr></thead><tbody>{emailJobs.map(job => <tr key={job.id}><td>{job.business_date}</td><td>{job.recipient_email}</td><td><span className="role-pill">{job.status}</span></td><td>{job.attempt_count}</td><td>{job.last_error || "—"}</td></tr>)}</tbody></table></div>}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>System diagnostics</h2><p>Local embedded SQLite database status.</p></div><Activity size={20} /></div>
      {!diagnostics ? <div className="staff-empty">Diagnostics are unavailable until the database connection is healthy.</div> : <div className="backup-info-grid">
        <div><b>Database connection</b><span className="diagnostic-good">Connected · {diagnostics.database_name}</span></div>
        <div><b>Database engine</b><span>{diagnostics.server_version}</span></div>
        <div><b>Database schema</b><span>Migration version {diagnostics.schema_version}</span></div>
        <div><b>API binding</b><span>{diagnostics.api_host}</span></div>
        <div><b>Backup utility</b><span className={diagnostics.backup_available ? "diagnostic-good" : "diagnostic-bad"}>{diagnostics.backup_available ? "Embedded SQLite backup ready" : "Backup unavailable"}</span></div>
      </div>}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Database backup</h2><p>Create a full SQLite backup of F DORA data.</p></div><Download size={20} /></div>
      <div className="backup-info-grid">
        <div><b>Automatic backup location</b><span>Documents / F DORA Backups</span></div>
        <div><b>Backup format</b><span>SQLite database snapshot (.db + .sha256)</span></div>
        <div><b>Database file</b><span>Stored locally in your Windows AppData folder</span></div>
      </div>
      <div className="backup-warning"><b>Keep backups safe</b><p>Backup archives are not encrypted and contain sensitive business records and authentication hashes. Restrict access, and copy them to an encrypted external drive or trusted encrypted storage. A backup stored only on this computer will not protect you if the drive fails.</p></div>
      {confirmBackup ? <div className="backup-confirm"><span>Create a new full database backup now?</span><button className="primary-button" onClick={createBackup} disabled={backingUp}>{backingUp ? "Creating…" : "Confirm backup"}</button><button className="staff-quiet-button" onClick={() => setConfirmBackup(false)}>Cancel</button></div> : <button className="primary-button" onClick={() => setConfirmBackup(true)} disabled={backingUp}>{backingUp ? "Creating backup…" : "Create database backup"}</button>}
      {backup && <div className="backup-result"><b><Activity size={15} /> Latest backup created</b><span>{backup.filename}</span><small>{moneySize(backup.size_bytes)} · {new Date(backup.created_at_epoch * 1000).toLocaleString("en-LK")}</small><code>{backup.path}</code></div>}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Restore and recovery</h2><p>Recovery procedures for a damaged or replaced computer.</p></div><Activity size={20} /></div>
      <ol className="recovery-steps">
        <li>Install or open F DORA on the replacement or repaired computer and close it before replacing the database file.</li>
        <li>Keep a separate copy of the current database before attempting recovery.</li>
        <li>Verify the backup archive against its <code>.sha256</code> checksum file, then copy the backup <code>.db</code> file to <code>%APPDATA%\F DORA\fdora.db</code>.</li>
        <li>Reopen F DORA and verify users, products, bills, expenses and cash sessions before opening for business.</li>
      </ol>
      <div className="backup-warning"><b>Restore is manual in this release.</b><p>Do not overwrite a live database while F DORA is running. Back up any existing <code>fdora.db</code> file first before copying a backup into place.</p></div>
    </section>

    <section className="panel staff-form-panel">
      <div className="panel-heading">
        <div>
          <h2>Reset test data</h2>
          <p>After testing orders, bills, printing, and email reports, enter your owner password to clear all test transactions while keeping your menu, staff, and settings.</p>
        </div>
      </div>
      <form
        className="staff-form"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!resetPassword.trim()) {
            setResetStatus({ ok: false, text: "Enter your owner password first." });
            return;
          }
          setResettingData(true);
          setResetStatus(null);
          setError("");
          setMessage("");
          try {
            const res = await apiRequest<{ ok: boolean; message: string }>(
              "/api/v1/admin/reset-test-data",
              { password: resetPassword },
              token,
            );
            setResetStatus({ ok: true, text: res.message });
            setMessage(res.message);
            setResetPassword("");
            setEmailJobs([]);
          } catch (err) {
            const msg = err instanceof Error ? err.message : "Could not reset test data.";
            setResetStatus({ ok: false, text: msg });
            setError(msg);
          } finally {
            setResettingData(false);
          }
        }}
      >
        <label>
          Owner password
          <input
            type="password"
            value={resetPassword}
            onChange={(e) => setResetPassword(e.target.value)}
            placeholder="Enter owner password to confirm"
          />
        </label>
        <button className="primary-button" type="submit" disabled={resettingData}>
          {resettingData ? "Resetting…" : "Reset test data"}
        </button>
      </form>
      {resetStatus && (
        <div className={resetStatus.ok ? "staff-alert success" : "staff-alert error"}>
          {resetStatus.text}
        </div>
      )}
    </section>
  </div>;
}


function Dashboard({ token, role, onNavigate }: { token: string; role: string; onNavigate: (section: Section) => void }) {
  const today = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Colombo" });
  const [from, setFrom] = useState(today);
  const [to, setTo] = useState(today);
  const [orderType, setOrderType] = useState("all");
  const [data, setData] = useState<ReportData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  function loadDashboard(start = from, end = to, ot = orderType) {
    if (role === "waiter") { setLoading(false); return; }
    setLoading(true); setError("");
    const qs = new URLSearchParams({ from: start, to: end, order_type: ot });
    apiRequest<ReportData>("/api/v1/reports?" + qs.toString(), undefined, token)
      .then(result => setData(result))
      .catch(e => setError(e instanceof Error ? e.message : "Unable to load live figures."))
      .finally(() => setLoading(false));
  }

  useEffect(() => {
    loadDashboard(today, today, "all");
  }, [token, today, role]);

  function selectPeriod(period: "today" | "week" | "month") {
    const d = new Date(today + "T00:00:00");
    if (period === "week") { const day = (d.getDay() + 6) % 7; d.setDate(d.getDate() - day); }
    if (period === "month") d.setDate(1);
    const start = d.toLocaleDateString("en-CA");
    setFrom(start); setTo(today);
    loadDashboard(start, today, orderType);
  }

  if (role === "waiter") return <section className="panel placeholder-panel"><BrandAvatar className="placeholder-icon" /><h2>Welcome to F DORA</h2><p>Your service workspace is ready. Check menu products from the navigation.</p></section>;
  return <div className="dashboard-live">
    {error && <div className="staff-alert error">{error}</div>}
    <section className="panel dashboard-filter-panel">
      <div className="reports-periods" style={{ marginTop: 0 }}>
        <button type="button" onClick={() => selectPeriod("today")}>Today</button>
        <button type="button" onClick={() => selectPeriod("week")}>This week</button>
        <button type="button" onClick={() => selectPeriod("month")}>This month</button>
      </div>
      <div className="filter-bar" style={{ margin: "12px 0 0" }}>
        <label>From<input type="date" value={from} max={today} onChange={e => setFrom(e.target.value)} /></label>
        <label>To<input type="date" value={to} min={from} max={today} onChange={e => setTo(e.target.value)} /></label>
        <label>Service<select value={orderType} onChange={e => setOrderType(e.target.value)}><option value="all">All types</option><option value="dine_in">Dine In</option><option value="takeaway">Takeaway</option></select></label>
        <button className="primary-button" onClick={() => loadDashboard()} disabled={loading}><Filter size={14} /> Apply</button>
      </div>
    </section>

    <div className="stats-grid">
      <article className="stat-card"><div className="stat-top"><span>Paid sales</span><span className="stat-icon red"><CircleDollarSign size={19} /></span></div><strong>{loading ? "—" : "Rs. " + formatMoney(data?.summary.sales || "0")}</strong><small className="neutral">{loading ? "Loading live totals" : (data?.summary.bill_count || 0) + " paid bills"}</small></article>
      <article className="stat-card"><div className="stat-top"><span>Cash In (Opening)</span><span className="stat-icon gold"><ClipboardList size={19} /></span></div><strong>{loading ? "—" : "Rs. " + formatMoney(data?.summary.cash_in_opening || "0")}</strong><small className="neutral">Register float for period</small></article>
      <article className="stat-card"><div className="stat-top"><span>Recorded expenses</span><span className="stat-icon blue"><Wallet size={19} /></span></div><strong>{loading ? "—" : "Rs. " + formatMoney(data?.summary.expenses || "0")}</strong><small className="neutral">Active expenses in range</small></article>
      <article className="stat-card"><div className="stat-top"><span>Sales less expenses</span><span className="stat-icon green"><TrendingUp size={19} /></span></div><strong>{loading ? "—" : "Rs. " + formatMoney(data?.summary.sales_less_expenses || "0")}</strong><small className="neutral">Operating estimate</small></article>
    </div>

    {data && <AnalyticsGraphs data={data} />}

    <div className="content-grid">
      <section className="panel orders-panel">
        <div className="panel-heading"><div><h2>Sales breakdown</h2><p>Paid sales by dine-in and takeaway service</p></div><button className="text-button" onClick={() => onNavigate("Reports")}>View reports →</button></div>
        {loading ? <div className="staff-empty">Loading sales data…</div> : !data || data.service_breakdown.length === 0 ? <div className="staff-empty">No paid sales recorded in this period.</div> : <div className="dashboard-service-list">{data.service_breakdown.map(item => <div key={item.service}><span>{item.service.replace("_", " ")}</span><b>Rs. {formatMoney(item.amount)}</b><small>{item.bills} paid bills</small></div>)}</div>}
      </section>
      <section className="panel quick-panel">
        <div className="panel-heading"><div><h2>Quick actions</h2><p>Common tasks at a glance</p></div></div>
        <div className="quick-actions">
          <button onClick={() => onNavigate("Point of Sale")}><span className="quick-icon red"><ShoppingBag size={19} /></span><span><b>New order & bill</b><small>Order and pay at the same time</small></span><span className="quick-arrow">→</span></button>
          <button onClick={() => onNavigate("Cash Closing")}><span className="quick-icon gold"><CircleDollarSign size={19} /></span><span><b>Cash register</b><small>Enter opening cash or close register</small></span><span className="quick-arrow">→</span></button>
          {role === "owner" && <button onClick={() => onNavigate("Products")}><span className="quick-icon green"><Coffee size={19} /></span><span><b>Manage products</b><small>Update menu and prices</small></span><span className="quick-arrow">→</span></button>}
          <button onClick={() => onNavigate("Expenses")}><span className="quick-icon blue"><CreditCard size={19} /></span><span><b>Add expense</b><small>Record a restaurant expense</small></span><span className="quick-arrow">→</span></button>
        </div>
      </section>
    </div>
    <div className="dashboard-live-footer"><span><Activity size={14} /> Live database figures</span><span>Period: {from} to {to} · Asia/Colombo</span><button className="text-button" onClick={() => onNavigate("Reports")}>Open full reports & Excel →</button></div>
  </div>;
}

function App() {
  const [auth, setAuth] = useState<{ token: string; user: AuthUser } | null>(null);
  const [restoring, setRestoring] = useState(true);
  const [active, setActive] = useState<Section>("Dashboard");
  const [theme, setTheme] = useState<"dark" | "light">(() => (localStorage.getItem("fdora_theme") === "light" ? "light" : "dark"));

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("fdora_theme", theme);
  }, [theme]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const token = await tauriCore()?.invoke<string>("read_auth_token");
        if (token) {
          const user = await apiRequest<AuthUser>("/api/v1/auth/me", undefined, token);
          if (!cancelled) setAuth({ token, user });
        }
      } catch { /* no saved session, or it is no longer valid */ }
      finally { if (!cancelled) setRestoring(false); }
    })();
    return () => { cancelled = true; };
  }, []);

  const handleAuthenticated = (token: string, user: AuthUser) => {
    setAuth({ token, user });
    void tauriCore()?.invoke("save_auth_token", { token }).catch(() => {});
  };

  const signOut = () => {
    setAuth(null);
    void tauriCore()?.invoke("clear_auth_token").catch(() => {});
  };

  if (restoring) return <div className="auth-screen"><section className="auth-card"><div className="auth-brand"><BrandAvatar className="auth-brand-icon" /><div><b>FOODORA</b><small>RESTAURANT POS</small></div></div><div className="auth-message">Restoring your saved session…</div></section></div>;
  if (!auth) return <AuthGate onAuthenticated={handleAuthenticated} />;

  let sectionContent: ReactNode;
  switch (active) {
    case "Staff & Usage":
      sectionContent = auth.user.role === "owner" ? <StaffManagement token={auth.token} /> : null;
      break;
    case "Products":
      sectionContent = <ProductManagement token={auth.token} role={auth.user.role} />;
      break;
    case "Point of Sale":
      sectionContent = <PointOfSale token={auth.token} role={auth.user.role} onOpenCash={() => setActive("Cash Closing")} />;
      break;
    case "Bill History":
      sectionContent = <BillHistory token={auth.token} />;
      break;
    case "Expenses":
      sectionContent = <ExpenseManagement token={auth.token} role={auth.user.role} />;
      break;
    case "Cash Closing":
      sectionContent = <CashClosing token={auth.token} />;
      break;
    case "Reports":
      sectionContent = <Reports token={auth.token} />;
      break;
    case "Settings":
      sectionContent = auth.user.role === "owner" ? <SettingsWorkspace token={auth.token} username={auth.user.username} /> : null;
      break;
    case "Dashboard":
      sectionContent = <Dashboard token={auth.token} role={auth.user.role} onNavigate={setActive} />;
      break;
    default:
      sectionContent = null;
  }

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <BrandAvatar className="brand-mark" />
          <div><strong>FOODORA</strong><span>RESTAURANT POS</span></div>
        </div>
        <div className="workspace-label">WORKSPACE</div>
        <nav className="nav-list">
          {navigation.filter(item => (auth.user.role === "owner" || (item.label !== "Staff & Usage" && item.label !== "Settings")) && (auth.user.role !== "waiter" || (item.label !== "Bill History" && item.label !== "Expenses" && item.label !== "Cash Closing" && item.label !== "Reports"))).map(({ label, icon: Icon }) => (
            <button key={label} className={active === label ? "nav-item active" : "nav-item"} onClick={() => setActive(label)}>
              <Icon size={18} strokeWidth={1.8} /><span>{label}</span>
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <div className="connection"><span className="connection-dot" /><div><b>Signed in</b><small>{auth.user.role} access</small></div></div>
          <button className="profile" onClick={signOut} title="Sign out"><div className="avatar">{auth.user.display_name.slice(0, 2).toUpperCase()}</div><div><b>{auth.user.display_name}</b><small>{auth.user.role} account</small></div><ChevronDown size={16} /></button>
        </div>
      </aside>

      <main className="main-area">
        <header className="topbar">
          <div className="breadcrumb"><span>FOODORA</span><b>/</b>{active}</div>
          <div className="top-actions">
            <div className="date-chip"><Clock3 size={15} /> {new Date().toLocaleDateString("en-LK", { weekday: "long", day: "2-digit", month: "long", year: "numeric" })}</div>
            <button
              className="theme-toggle"
              type="button"
              onClick={() => setTheme((prev) => (prev === "dark" ? "light" : "dark"))}
              title={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
              aria-label={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
            >
              {theme === "dark" ? <Sun size={15} /> : <Moon size={15} />}
              <span>{theme === "dark" ? "Light" : "Dark"}</span>
            </button>
            <button className="icon-button" aria-label="Notifications"><Bell size={18} /><i /></button>
            <div className="top-avatar">{auth.user.display_name.slice(0, 2).toUpperCase()}</div>
          </div>
        </header>

        <section className="page-content">
          <div className="welcome-row">
            <div><div className="eyebrow">RESTAURANT OVERVIEW</div><h1>{active === "Dashboard" ? `Welcome, ${auth.user.display_name}` : active}</h1><p>{active === "Dashboard" ? "Here’s what’s happening at your restaurant today." : "Your restaurant operations, all in one place."}</p></div>
            <button className="primary-button" onClick={() => setActive("Point of Sale")}><Plus size={17} /> New order & bill</button>
          </div>

          {sectionContent}
          <footer>© 2026 Foodora Restaurant POS <span>Designed for simple, reliable restaurant operations.</span></footer>
        </section>
      </main>
    </div>
  );
}

export default App;
