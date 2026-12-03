import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import * as XLSX from "xlsx";
import {
  Activity, Bell, ChefHat, ChevronDown, CircleDollarSign, ClipboardList, ReceiptText,
  Clock3, Coffee, CreditCard, LayoutDashboard, Package,
  Plus, Search, Settings, ShoppingBag, Table2, TrendingUp, Wallet, Users, Download, Printer, CalendarDays
} from "lucide-react";


type AuthUser = { id: string; display_name: string; username: string; role: string };
type AuthResult = { access_token: string; must_change_password: boolean; user: AuthUser };
type SetupCredentials = { username: string; temporary_password: string; recovery_key: string; recovery_email: string; message: string; warning: string };
const API_BASE = "http://127.0.0.1:8787";

const tauriCore = () => (window as unknown as { __TAURI__?: { core?: { invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T> } } }).__TAURI__?.core;

async function apiRequest<T>(path: string, body?: unknown, token?: string, method?: "POST" | "PATCH"): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    method: method ?? (body === undefined ? "GET" : "POST"),
    headers: { "Content-Type": "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
    ...(body === undefined ? {} : { body: JSON.stringify(body) })
  });
  if (!response.ok) {
    if (response.status === 409) throw new Error(path.includes("/auth/initialize") ? "F DORA has already been initialized. Please log in." : path.endsWith("/pay") ? "This order has already been paid or is no longer active. Refresh the order list." : path.includes("/orders/") ? "This order or product is no longer available. Refresh and try again." : path.includes("/expense-categories") ? "That expense category already exists. Choose a different name." : path.includes("/expenses/") ? "This expense has already been cancelled or changed. Refresh the expense history." : "That username is already in use. Choose another username.");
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

function AuthGate({ onAuthenticated }: { onAuthenticated: (token: string, user: AuthUser) => void }) {
  const [screen, setScreen] = useState<"checking" | "unavailable" | "setup" | "credentials" | "login" | "change" | "recover">("checking");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [credentials, setCredentials] = useState<SetupCredentials | null>(null);
  const [pendingToken, setPendingToken] = useState("");
  const [login, setLogin] = useState({ username: "owner", password: "" });
  const [email, setEmail] = useState("");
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
    const result = await apiRequest<SetupCredentials>("/api/v1/auth/initialize", { recovery_email: email });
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
    // All sessions are revoked server-side after a password change, so any
    // securely stored token is now invalid.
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
      <div className="auth-brand"><span className="auth-brand-icon"><ChefHat size={27} /></span><div><b>F DORA</b><small>RESTAURANT POS</small></div></div>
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
        <form onSubmit={event => submit(event, initialize)}>{field("Owner recovery email", email, setEmail, "email", "you@example.com")}<button className="auth-submit" disabled={busy}>{busy ? "Setting up…" : "Create Owner account"}</button></form>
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

type Section = "Dashboard" | "Point of Sale" | "Tables" | "Orders" | "Bill History" | "Products" | "Expenses" | "Cash Closing" | "Reports" | "Staff & Usage" | "Settings";

const navigation: { label: Section; icon: typeof LayoutDashboard }[] = [
  { label: "Dashboard", icon: LayoutDashboard },
  { label: "Point of Sale", icon: ShoppingBag },
  { label: "Tables", icon: Table2 },
  { label: "Orders", icon: ClipboardList },
  { label: "Bill History", icon: ReceiptText },
  { label: "Products", icon: Package },
  { label: "Expenses", icon: Wallet },
  { label: "Cash Closing", icon: Wallet },
  { label: "Reports", icon: TrendingUp },
  { label: "Staff & Usage", icon: Users },
  { label: "Settings", icon: Settings }
];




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

  const filtered = users.filter(user => `${user.display_name} ${user.username} ${user.role}`.toLowerCase().includes(search.toLowerCase()));
  const date = (value: string | null) => value ? new Date(value).toLocaleString("en-LK", { dateStyle: "medium", timeStyle: "short" }) : "Never";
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
      <div className="panel-heading"><div><h2>Staff accounts</h2><p>Account status and recent sign-in activity</p></div><span className="period-tag">{users.length} ACCOUNTS</span></div>
      <div className="table-tools"><div className="search-box"><Search size={15} /><input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search by name, username or role…" /></div><button className="filter-button" onClick={() => void refresh()} disabled={loading}>↻ Refresh</button></div>
      {loading ? <div className="staff-empty">Loading staff accounts…</div> : filtered.length === 0 ? <div className="staff-empty">No matching staff accounts found.</div> : <div className="staff-table-wrap"><table className="staff-table"><thead><tr><th>STAFF MEMBER</th><th>ROLE</th><th>STATUS</th><th>LAST LOGIN</th><th>CREATED</th><th>ACTIONS</th></tr></thead><tbody>{filtered.map(user => <tr key={user.id}><td><b>{user.display_name}</b><small>@{user.username}</small></td><td><span className="role-pill">{user.role}</span></td><td><span className={user.is_active ? "staff-status active" : "staff-status disabled"}>{user.is_active ? "Active" : "Disabled"}</span></td><td>{date(user.last_login_at)}</td><td>{date(user.created_at)}</td><td>{user.role === "owner" ? <span className="owner-label">Protected owner</span> : <div className="staff-actions"><button onClick={() => { setEditing(user); setShowCreate(false); setEditForm({ display_name: user.display_name, role: user.role }); }}>Edit</button><button onClick={() => void resetPassword(user)} disabled={busy || !user.is_active} title={user.is_active ? "Generate a temporary password" : "Reactivate this account before resetting its password"}>Reset password</button><button className={user.is_active ? "danger-action" : "activate-action"} onClick={() => void toggleActive(user)} disabled={busy}>{user.is_active ? "Disable" : "Reactivate"}</button></div>}</td></tr>)}</tbody></table></div>}
    </section>
    <section className="panel audit-panel"><div className="panel-heading"><div><h2>Recent audit history</h2><p>Latest 100 recorded staff administration events</p></div><span className="period-tag">AUDIT LOG</span></div>{loading ? <div className="staff-empty">Loading audit history…</div> : audit.length === 0 ? <div className="staff-empty">No audit events recorded yet.</div> : <div className="audit-list">{audit.map(item => <article key={item.id}><span className="audit-marker" /><div><b>{item.action.replaceAll(".", " ")}</b><p>{item.actor_name ?? "System"} · {item.entity_type}{item.entity_id ? ` · ${item.entity_id.slice(0, 8)}` : ""}</p><small>{detail(item.details)}</small></div><time>{date(item.created_at)}</time></article>)}</div>}</section>
    {overview ? <p className="module-note">Installation ID: {overview.installation_id} · External registry: {overview.registry_enabled ? "Enabled" : "Disabled"}. This installation is not shared with a central service unless the Owner enables it.</p> : null}
  </div>;
}


type CatalogCategory = { id: string; name: string; sort_order: number };
type CatalogProduct = { id: string; category_id: string | null; category_name: string | null; name: string; description: string | null; current_price: string; is_available: boolean };

function ProductManagement({ token, role }: { token: string; role: string }) {
  const [categories, setCategories] = useState<CatalogCategory[]>([]);
  const [products, setProducts] = useState<CatalogProduct[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [categoryName, setCategoryName] = useState("");
  const [productForm, setProductForm] = useState({ name: "", category_id: "", description: "", current_price: "" });
  const [saving, setSaving] = useState(false);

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
        description: productForm.description || null, current_price: productForm.current_price, is_available: true
      }, token, "POST");
      setProductForm({ name: "", category_id: "", description: "", current_price: "" });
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

  return <div className="catalog-workspace">
    <div className="catalog-heading"><div><h2>Menu catalogue</h2><p>Manage the products and prices shown at the point of sale.</p></div><span className="period-tag">{products.length} PRODUCTS</span></div>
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
        <button className="primary-button" disabled={saving || !productForm.current_price}>Add product</button>
      </form>
    </div>}
    <section className="panel catalog-list">
      <div className="panel-heading"><div><h2>Available menu items</h2><p>Current selling prices. Historical order prices will remain unchanged.</p></div><button className="text-button" onClick={() => void refresh()}>Refresh ↻</button></div>
      {loading ? <p className="catalog-empty">Loading menu…</p> : products.length === 0 ? <p className="catalog-empty">No products yet. Add your first menu item above.</p> :
        <div className="catalog-table"><div className="catalog-row catalog-table-head"><span>PRODUCT</span><span>CATEGORY</span><span>PRICE</span><span>STATUS</span>{role === "owner" && <span>ACTION</span>}</div>
          {products.map(product => <div className="catalog-row" key={product.id}><div><b>{product.name}</b>{product.description && <small>{product.description}</small>}</div><span>{product.category_name || "Uncategorised"}</span><strong>Rs. {Number(product.current_price).toLocaleString("en-LK", { minimumFractionDigits: 2 })}</strong><span className={product.is_available ? "catalog-available" : "catalog-unavailable"}>{product.is_available ? "Available" : "Unavailable"}</span>{role === "owner" && <button className="text-button" onClick={() => void toggleAvailability(product)}>{product.is_available ? "Disable" : "Enable"}</button>}</div>)}
        </div>}
    </section>
  </div>;
}


type PosTable = { id: string; table_number: string; capacity: number; is_occupied: boolean };
type CreatedPosOrder = { id: string; order_number: number; order_type: string; table_number: string | null; status: string; item_count: number; subtotal: string; kitchen_ticket_number: number; message: string };

function PointOfSale({ token }: { token: string }) {
  const [products, setProducts] = useState<CatalogProduct[]>([]);
  const [categories, setCategories] = useState<CatalogCategory[]>([]);
  const [tables, setTables] = useState<PosTable[]>([]);
  const [orderType, setOrderType] = useState<"dine_in" | "takeaway">("dine_in");
  const [tableId, setTableId] = useState("");
  const [categoryId, setCategoryId] = useState("all");
  const [search, setSearch] = useState("");
  const [cart, setCart] = useState<Record<string, number>>({});
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [created, setCreated] = useState<CreatedPosOrder | null>(null);

  async function refresh() {
    setLoading(true); setError("");
    try {
      const [p, c, t] = await Promise.all([
        apiRequest<CatalogProduct[]>("/api/v1/products", undefined, token),
        apiRequest<CatalogCategory[]>("/api/v1/categories", undefined, token),
        apiRequest<PosTable[]>("/api/v1/tables", undefined, token)
      ]);
      setProducts(p.filter(item => item.is_available)); setCategories(c); setTables(t);
    } catch (err) { setError(err instanceof Error ? err.message : "Could not load point of sale."); }
    finally { setLoading(false); }
  }
  useEffect(() => { void refresh(); }, [token]);

  const visibleProducts = products.filter(p =>
    (categoryId === "all" || p.category_id === categoryId) &&
    (p.name.toLowerCase().includes(search.toLowerCase()) || (p.category_name || "").toLowerCase().includes(search.toLowerCase()))
  );
  const cartLines = products.filter(p => (cart[p.id] || 0) > 0);
  const total = cartLines.reduce((sum, p) => sum + Number(p.current_price) * cart[p.id], 0);
  const availableTables = tables.filter(t => !t.is_occupied);

  function add(product: CatalogProduct) {
    setCreated(null); setCart(v => ({ ...v, [product.id]: Math.min((v[product.id] || 0) + 1, 99) }));
  }
  function changeQuantity(id: string, amount: number) {
    setCart(v => { const next = { ...v }; const quantity = (next[id] || 0) + amount; if (quantity <= 0) delete next[id]; else next[id] = Math.min(quantity, 99); return next; });
  }
  async function submitOrder() {
    if (!cartLines.length) { setError("Add at least one product to the order."); return; }
    if (orderType === "dine_in" && !tableId) { setError("Select an available table."); return; }
    setSaving(true); setError(""); setCreated(null);
    try {
      const result = await apiRequest<CreatedPosOrder>("/api/v1/orders", {
        order_type: orderType, table_id: orderType === "dine_in" ? tableId : null,
        items: cartLines.map(p => ({ product_id: p.id, quantity: cart[p.id] }))
      }, token, "POST");
      setCreated(result); setCart({}); setTableId(""); await refresh();
    } catch (err) { setError(err instanceof Error ? err.message : "Could not save order."); }
    finally { setSaving(false); }
  }

  return <div className="pos-workspace">
    <div className="pos-toolbar"><div><h2>Point of Sale</h2><p>Create a dine-in or takeaway order.</p></div><button className="text-button" onClick={() => void refresh()}>Refresh menu ↻</button></div>
    {error && <div className="auth-alert">{error}</div>}
    {created && <div className="pos-success"><b>Order #{created.order_number} saved successfully</b><span>{created.order_type === "dine_in" ? `Table ${created.table_number}` : "Takeaway"} · {created.item_count} items · Rs. {Number(created.subtotal).toLocaleString("en-LK", { minimumFractionDigits: 2 })}</span><small>Kitchen ticket #{created.kitchen_ticket_number} created. Printing will be connected in the kitchen module.</small></div>}
    <div className="pos-type-switch"><button className={orderType === "dine_in" ? "selected" : ""} onClick={() => { setOrderType("dine_in"); setTableId(""); }}>Dine-in</button><button className={orderType === "takeaway" ? "selected" : ""} onClick={() => { setOrderType("takeaway"); setTableId(""); }}>Takeaway</button></div>
    {orderType === "dine_in" && <section className="panel pos-tables"><div className="panel-heading"><div><h2>Select a table</h2><p>Occupied tables cannot receive a new order.</p></div><span className="period-tag">{availableTables.length} AVAILABLE</span></div><div className="pos-table-grid">{tables.map(table => <button key={table.id} disabled={table.is_occupied} className={`pos-table ${table.is_occupied ? "occupied" : ""} ${tableId === table.id ? "chosen" : ""}`} onClick={() => setTableId(table.id)}><b>{table.table_number}</b><small>{table.is_occupied ? "Occupied" : `${table.capacity} seats`}</small></button>)}</div>{tables.length === 0 && <p className="catalog-empty">No restaurant tables have been configured yet.</p>}</section>}
    <div className="pos-main-grid">
      <section className="panel pos-menu"><div className="panel-heading"><div><h2>Menu</h2><p>Select items to add them to the order.</p></div></div><input className="pos-search" value={search} onChange={e => setSearch(e.target.value)} placeholder="Search menu items…" /><div className="pos-categories"><button className={categoryId === "all" ? "active" : ""} onClick={() => setCategoryId("all")}>All items</button>{categories.map(c => <button key={c.id} className={categoryId === c.id ? "active" : ""} onClick={() => setCategoryId(c.id)}>{c.name}</button>)}</div>
        {loading ? <p className="catalog-empty">Loading menu…</p> : <div className="pos-product-grid">{visibleProducts.map(product => <button className="pos-product" key={product.id} onClick={() => add(product)}><span><b>{product.name}</b><small>{product.category_name || "Menu item"}</small></span><strong>Rs. {Number(product.current_price).toLocaleString("en-LK", { minimumFractionDigits: 2 })}</strong><i>+ Add</i></button>)}</div>}
        {!loading && visibleProducts.length === 0 && <p className="catalog-empty">No available products match your search.</p>}
      </section>
      <section className="panel pos-cart"><div className="panel-heading"><div><h2>Current order</h2><p>{cartLines.length} different items</p></div><button className="text-button" onClick={() => setCart({})}>Clear</button></div>
        {cartLines.length === 0 ? <div className="pos-cart-empty"><ShoppingBag size={28}/><b>Your order is empty</b><small>Add menu items to get started.</small></div> : <div className="pos-cart-lines">{cartLines.map(product => <div className="pos-cart-line" key={product.id}><div><b>{product.name}</b><small>Rs. {Number(product.current_price).toLocaleString("en-LK", { minimumFractionDigits: 2 })} each</small></div><div className="pos-quantity"><button onClick={() => changeQuantity(product.id, -1)}>−</button><b>{cart[product.id]}</b><button onClick={() => changeQuantity(product.id, 1)}>+</button></div><strong>Rs. {(Number(product.current_price) * cart[product.id]).toLocaleString("en-LK", { minimumFractionDigits: 2 })}</strong></div>)}</div>}
        <div className="pos-total"><span>Order subtotal</span><b>Rs. {total.toLocaleString("en-LK", { minimumFractionDigits: 2 })}</b></div><button className="primary-button pos-submit" disabled={saving || loading || cartLines.length === 0 || (orderType === "dine_in" && !tableId)} onClick={() => void submitOrder()}>{saving ? "Saving order…" : "Create order & kitchen ticket"}</button><small className="pos-note">Payment is collected after the customer finishes. This step does not mark the order as paid.</small>
      </section>
    </div>
  </div>;
}


type ManagedDiningTable = { id: string; table_number: string; capacity: number; is_active: boolean; is_occupied: boolean };
function TableManagement({ token, role }: { token: string; role: string }) {
  const [tables,setTables]=useState<ManagedDiningTable[]>([]);
  const [number,setNumber]=useState(""); const [capacity,setCapacity]=useState("4");
  const [loading,setLoading]=useState(true); const [busy,setBusy]=useState(false); const [error,setError]=useState(""); const [notice,setNotice]=useState("");
  const owner=role==="owner";
  async function refresh(){setLoading(true);setError("");try{setTables(await apiRequest<ManagedDiningTable[]>("/api/v1/tables/manage",undefined,token));}catch(e){setError(e instanceof Error?e.message:"Could not load tables.");}finally{setLoading(false);}}
  useEffect(()=>{void refresh();},[token]);
  async function create(event:FormEvent<HTMLFormElement>){event.preventDefault();setBusy(true);setError("");setNotice("");try{await apiRequest("/api/v1/tables",{table_number:number,capacity:Number(capacity)},token,"POST");setNumber("");setCapacity("4");setNotice("Dining table created.");await refresh();}catch(e){setError(e instanceof Error?e.message:"Could not create table.");}finally{setBusy(false);}}
  async function update(table:ManagedDiningTable,patch:Partial<ManagedDiningTable>){setBusy(true);setError("");setNotice("");try{await apiRequest("/api/v1/tables/"+table.id,patch,token,"PATCH");setNotice("Table updated.");await refresh();}catch(e){setError(e instanceof Error?e.message:"Could not update table.");}finally{setBusy(false);}}
  return <div className="panel table-management"><div className="panel-heading"><div><h2>Dining tables</h2><p>Manage seating and current table occupancy.</p></div><button className="text-button" onClick={()=>void refresh()}>Refresh ↻</button></div>
    {error&&<div className="auth-alert">{error}</div>}{notice&&<div className="auth-alert success">{notice}</div>}
    {owner&&<form className="table-create-form" onSubmit={create}><label>Table name / number<input value={number} onChange={e=>setNumber(e.target.value)} placeholder="e.g. Table 01" maxLength={20} required/></label><label>Seats<input type="number" min="1" max="100" value={capacity} onChange={e=>setCapacity(e.target.value)} required/></label><button className="primary-button" disabled={busy}>Add table</button></form>}
    {loading?<p className="catalog-empty">Loading tables…</p>:<div className="managed-table-grid">{tables.map(t=><article className={"managed-table-card "+(!t.is_active?"inactive":"")} key={t.id}><div className="managed-table-top"><b>{t.table_number}</b><span className={t.is_occupied?"table-state occupied-state":t.is_active?"table-state free-state":"table-state inactive-state"}>{t.is_occupied?"Occupied":t.is_active?"Available":"Disabled"}</span></div><p>{t.capacity} seats</p>{owner&&<div className="managed-table-actions"><button disabled={busy||t.is_occupied} onClick={()=>void update(t,{is_active:!t.is_active})}>{t.is_active?"Disable":"Enable"}</button><button disabled={busy} onClick={()=>{const value=window.prompt("Enter a new table name or number",t.table_number);if(value?.trim())void update(t,{table_number:value.trim()});}}>Rename</button><button disabled={busy} onClick={()=>{const value=window.prompt("Enter seating capacity",String(t.capacity));if(value&&Number(value)>=1&&Number(value)<=100)void update(t,{capacity:Number(value)});}}>Edit seats</button></div>}</article>)}</div>}
    {!loading&&tables.length===0&&<p className="catalog-empty">No dining tables configured. Add your first table above.</p>}
  </div>;
}

type ActiveOrder = { id:string; order_number:number; order_type:string; table_number:string|null; status:string; item_count:number; subtotal:string; items_summary:string|null; opened_at:string; opened_by:string; latest_ticket_number:number|null };
type BillLine = { product_name:string; quantity:string; unit_price:string; line_total:string };
type BillPreview = { order_id:string; order_number:number; order_type:string; table_number:string|null; status:string; subtotal:string; items:BillLine[] };
type PaidReceipt = { bill_id:string; bill_number:number; order_id:string; order_number:number; subtotal:string; total_amount:string; amount_received:string; change_given:string; payment_method:string; restaurant_name:string;restaurant_address:string;restaurant_phone:string;restaurant_email:string;receipt_footer:string;items:BillLine[]; message:string };

function OrderManagement({token,role}:{token:string;role:string}) {
  const [orders,setOrders]=useState<ActiveOrder[]>([]);
  const [products,setProducts]=useState<CatalogProduct[]>([]);
  const [selected,setSelected]=useState("");
  const [cart,setCart]=useState<Record<string,number>>({});
  const [bill,setBill]=useState<BillPreview|null>(null);
  const [amountReceived,setAmountReceived]=useState("");
  const [receipt,setReceipt]=useState<PaidReceipt|null>(null);
  const [loading,setLoading]=useState(true);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const [notice,setNotice]=useState("");
  async function refresh(){
    setLoading(true);setError("");
    try{
      const [o,p]=await Promise.all([
        apiRequest<ActiveOrder[]>("/api/v1/orders",undefined,token),
        apiRequest<CatalogProduct[]>("/api/v1/products",undefined,token)
      ]);
      setOrders(o);setProducts(p.filter(x=>x.is_available));
      if(selected&&!o.some(x=>x.id===selected)){setSelected("");setBill(null);}
    }catch(e){setError(e instanceof Error?e.message:"Could not load active orders.");}
    finally{setLoading(false);}
  }
  useEffect(()=>{void refresh();},[token]);
  const chosen=orders.find(o=>o.id===selected);
  const lines=products.filter(p=>(cart[p.id]||0)>0);
  const changeAmount=amountReceived.trim()!==""&&Number.isFinite(Number(amountReceived))&&bill
    ? Math.max(0,Number(amountReceived)-Number(bill.subtotal)):null;
  function quantity(id:string,n:number){
    setCart(v=>{const next={...v};const q=(next[id]||0)+n;if(q<=0)delete next[id];else next[id]=Math.min(99,q);return next;});
  }
  async function addItems(){
    if(!selected||!lines.length)return;
    setBusy(true);setError("");setNotice("");
    try{
      const result=await apiRequest<CreatedPosOrder>("/api/v1/orders/"+selected+"/items",{items:lines.map(p=>({product_id:p.id,quantity:cart[p.id]}))},token,"POST");
      setNotice("Additional items added. Kitchen ticket #"+result.kitchen_ticket_number+" created with only the new items.");
      setCart({});setBill(null);await refresh();
    }catch(e){setError(e instanceof Error?e.message:"Could not add items to this order.");}
    finally{setBusy(false);}
  }
  async function previewBill(){
    if(!selected)return;
    setBusy(true);setError("");setNotice("");
    try{
      const result=await apiRequest<BillPreview>("/api/v1/orders/"+selected+"/bill",undefined,token);
      setBill(result);setAmountReceived(result.subtotal);
    }catch(e){setError(e instanceof Error?e.message:"Could not prepare the bill.");}
    finally{setBusy(false);}
  }
  async function takePayment(){
    if(!selected||!bill)return;
    if(role!=="owner"&&role!=="cashier"){setError("Only the Owner or Cashier can receive payment.");return;}
    setBusy(true);setError("");setNotice("");
    try{
      const result=await apiRequest<PaidReceipt>("/api/v1/orders/"+selected+"/pay",{amount_received:amountReceived},token,"POST");
      setReceipt(result);setSelected("");setBill(null);setCart({});setAmountReceived("");
      await refresh();
    }catch(e){setError(e instanceof Error?e.message:"Could not record the payment.");}
    finally{setBusy(false);}
  }
  return <div className="order-management">
    <div className="panel">
      <div className="panel-heading"><div><h2>Active orders</h2><p>Open restaurant orders that have not been paid and closed.</p></div><button className="text-button" onClick={()=>void refresh()}>Refresh ↻</button></div>
      {error&&<div className="auth-alert">{error}</div>}
      {notice&&<div className="auth-alert success">{notice}</div>}
      {loading?<p className="catalog-empty">Loading active orders…</p>:orders.length===0?<p className="catalog-empty">There are no active orders right now.</p>:<div className="active-order-list">{orders.map(o=><button key={o.id} className={"active-order-card "+(selected===o.id?"selected":"")} onClick={()=>{setSelected(o.id);setBill(null);setCart({});}}><div><b>Order #{o.order_number}</b><span>{o.order_type==="dine_in"?(o.table_number||"Dine-in"):"Takeaway"} · {o.item_count} items</span><small>{o.items_summary||"No items"}</small></div><div><strong>Rs. {Number(o.subtotal).toLocaleString("en-LK",{minimumFractionDigits:2})}</strong><small>{o.status} · {o.opened_by}</small></div></button>)}</div>}
    </div>
    {chosen&&<div className="panel add-items-panel">
      <div className="panel-heading"><div><h2>Order #{chosen.order_number}</h2><p>Add more items or prepare the final customer bill.</p></div><span className="period-tag">TICKET #{chosen.latest_ticket_number??"—"}</span></div>
      <h3 className="order-section-title">Add more items</h3>
      <p className="order-helper">Only newly added items will be sent to the kitchen.</p>
      <div className="add-items-product-list">{products.map(p=><div className="add-items-product" key={p.id}><div><b>{p.name}</b><small>Rs. {Number(p.current_price).toLocaleString("en-LK",{minimumFractionDigits:2})}</small></div><div className="pos-quantity"><button onClick={()=>quantity(p.id,-1)}>−</button><b>{cart[p.id]||0}</b><button onClick={()=>quantity(p.id,1)}>+</button></div></div>)}</div>
      <button className="primary-button pos-submit" disabled={busy||!lines.length} onClick={()=>void addItems()}>{busy?"Saving…":"Add items & create additional kitchen ticket"}</button>
      <div className="bill-action-row"><div><h3 className="order-section-title">Customer billing</h3><p className="order-helper">Generate the final bill when the customer is ready to pay.</p></div><button className="primary-button" disabled={busy||chosen.item_count===0} onClick={()=>void previewBill()}>{busy?"Preparing…":"Prepare bill"}</button></div>
      {bill&&<div className="bill-panel">
        <div className="bill-heading"><div><b>F DORA · CUSTOMER BILL</b><small>Order #{bill.order_number} · {bill.order_type==="dine_in"?(bill.table_number||"Dine-in"):"Takeaway"}</small></div><strong>Rs. {Number(bill.subtotal).toLocaleString("en-LK",{minimumFractionDigits:2})}</strong></div>
        <div className="bill-lines"><div className="bill-line bill-line-head"><span>Item</span><span>Qty</span><span>Unit price</span><span>Total</span></div>{bill.items.map((item,i)=><div className="bill-line" key={i}><span>{item.product_name}</span><span>{item.quantity}</span><span>{Number(item.unit_price).toLocaleString("en-LK",{minimumFractionDigits:2})}</span><b>{Number(item.line_total).toLocaleString("en-LK",{minimumFractionDigits:2})}</b></div>)}</div>
        <div className="bill-total-row"><span>Total due</span><b>Rs. {Number(bill.subtotal).toLocaleString("en-LK",{minimumFractionDigits:2})}</b></div>
        <label className="cash-received-field"><span>Cash received (LKR)</span><input inputMode="decimal" value={amountReceived} onChange={e=>setAmountReceived(e.target.value)} placeholder="Enter amount received"/></label>
        <div className="cash-change-row"><span>Change to return</span><b>{changeAmount===null?"—":"Rs. "+changeAmount.toLocaleString("en-LK",{minimumFractionDigits:2})}</b></div>
        <button className="primary-button pos-submit" disabled={busy||role==="waiter"||!amountReceived.trim()||!Number.isFinite(Number(amountReceived))||Number(amountReceived)<Number(bill.subtotal)} onClick={()=>void takePayment()}>{busy?"Recording payment…":role==="waiter"?"Cashier or Owner required":"Confirm cash payment & close order"}</button>
        <small className="bill-footnote">Full payment only. Underpayment is rejected. The table is released after the payment is committed.</small>
      </div>}
    </div>}
    {receipt&&<div className="panel receipt-panel">
      <div className="panel-heading"><div><h2>{receipt.restaurant_name} · PAYMENT RECEIPT</h2><p>Bill #{receipt.bill_number} · Order #{receipt.order_number}</p></div><span className="receipt-paid">PAID</span></div>
      {(receipt.restaurant_address||receipt.restaurant_phone||receipt.restaurant_email)&&<div className="historical-receipt-meta"><span>{receipt.restaurant_address}</span><span>{receipt.restaurant_phone}</span><span>{receipt.restaurant_email}</span></div>}
      <div className="bill-lines"><div className="bill-line bill-line-head"><span>Item</span><span>Qty</span><span>Unit price</span><span>Total</span></div>{receipt.items.map((item,i)=><div className="bill-line" key={i}><span>{item.product_name}</span><span>{item.quantity}</span><span>{Number(item.unit_price).toLocaleString("en-LK",{minimumFractionDigits:2})}</span><b>{Number(item.line_total).toLocaleString("en-LK",{minimumFractionDigits:2})}</b></div>)}</div>
      <div className="receipt-summary"><div><span>Total</span><b>Rs. {Number(receipt.total_amount).toLocaleString("en-LK",{minimumFractionDigits:2})}</b></div><div><span>Cash received</span><b>Rs. {Number(receipt.amount_received).toLocaleString("en-LK",{minimumFractionDigits:2})}</b></div><div><span>Change</span><b>Rs. {Number(receipt.change_given).toLocaleString("en-LK",{minimumFractionDigits:2})}</b></div></div>
      <p className="receipt-business-footer">{receipt.receipt_footer}</p>
      <p className="order-helper">{receipt.message}</p>
      <button className="primary-button" onClick={()=>window.print()}>Print payment receipt</button>
    </div>}
  </div>;
}


type HistoricalBill = {
  id:string; bill_number:number; order_number:number; order_type:string; table_number:string|null;
  subtotal:string; total_amount:string; amount_received:string; change_given:string;
  payment_method:string; cashier_name:string; paid_at:string;
};
type HistoricalReceipt = HistoricalBill & {items:BillLine[];restaurant_name:string;restaurant_address:string;restaurant_phone:string;restaurant_email:string;receipt_footer:string};

function BillHistory({token}:{token:string}) {
  const [bills,setBills]=useState<HistoricalBill[]>([]);
  const [selected,setSelected]=useState<HistoricalReceipt|null>(null);
  const [search,setSearch]=useState("");
  const [fromDate,setFromDate]=useState("");
  const [toDate,setToDate]=useState("");
  const [loading,setLoading]=useState(true);
  const [error,setError]=useState("");
  const [busy,setBusy]=useState(false);
  async function refresh(){
    setLoading(true);setError("");
    try{setBills(await apiRequest<HistoricalBill[]>("/api/v1/bills",undefined,token));}
    catch(e){setError(e instanceof Error?e.message:"Could not load paid bill history.");}
    finally{setLoading(false);}
  }
  useEffect(()=>{void refresh();},[token]);
  async function openReceipt(id:string){
    setBusy(true);setError("");
    try{setSelected(await apiRequest<HistoricalReceipt>("/api/v1/bills/"+id,undefined,token));}
    catch(e){setError(e instanceof Error?e.message:"Could not retrieve this receipt.");}
    finally{setBusy(false);}
  }
  const filtered=bills.filter(b=>{
    const haystack=[b.bill_number,b.order_number,b.cashier_name,b.order_type,b.table_number||"",b.payment_method].join(" ").toLowerCase();
    const day=new Date(b.paid_at).toISOString().slice(0,10);
    return haystack.includes(search.toLowerCase())&&(!fromDate||day>=fromDate)&&(!toDate||day<=toDate);
  });
  const money=(value:string)=>Number(value).toLocaleString("en-LK",{minimumFractionDigits:2,maximumFractionDigits:2});
  const date=(value:string)=>new Date(value).toLocaleString("en-LK",{dateStyle:"medium",timeStyle:"short"});
  return <div className="bill-history-workspace">
    <section className="panel bill-history-panel">
      <div className="panel-heading"><div><h2>Paid bill history</h2><p>Find completed transactions and retrieve their original receipts.</p></div><button className="text-button" onClick={()=>void refresh()} disabled={loading}>Refresh ↻</button></div>
      {error&&<div className="auth-alert">{error}</div>}
      <div className="bill-history-tools">
        <label className="bill-history-search"><Search size={15}/><input value={search} onChange={e=>setSearch(e.target.value)} placeholder="Search bill, order, cashier or type…"/></label>
        <label>From<input type="date" value={fromDate} onChange={e=>setFromDate(e.target.value)}/></label>
        <label>To<input type="date" value={toDate} onChange={e=>setToDate(e.target.value)}/></label>
        <button className="filter-button" onClick={()=>{setSearch("");setFromDate("");setToDate("");}}>Clear filters</button>
      </div>
      <div className="bill-history-count">{loading?"Loading transactions…":`${filtered.length} of ${bills.length} paid bills · latest 500`}</div>
      {loading?<div className="staff-empty">Loading bill history…</div>:filtered.length===0?<div className="staff-empty">No paid bills match your search or date filters.</div>:<div className="bill-history-table-wrap"><table className="bill-history-table"><thead><tr><th>BILL</th><th>ORDER / SERVICE</th><th>PAID AT</th><th>CASHIER</th><th>TOTAL</th><th>PAYMENT</th><th></th></tr></thead><tbody>{filtered.map(b=><tr key={b.id}><td><b>#{b.bill_number}</b><small>Order #{b.order_number}</small></td><td>{b.order_type==="dine_in"?(b.table_number||"Dine-in"):"Takeaway"}</td><td>{date(b.paid_at)}</td><td>{b.cashier_name}</td><td><strong>Rs. {money(b.total_amount)}</strong></td><td><span className="history-paid-tag">{b.payment_method}</span></td><td><button className="history-view-button" onClick={()=>void openReceipt(b.id)} disabled={busy}>View receipt</button></td></tr>)}</tbody></table></div>}
    </section>
    {selected&&<section className="panel receipt-panel historical-receipt">
      <div className="panel-heading"><div><h2>{selected.restaurant_name} · PAYMENT RECEIPT</h2><p>Bill #{selected.bill_number} · Order #{selected.order_number}</p></div><span className="receipt-paid">PAID</span></div>
      {(selected.restaurant_address||selected.restaurant_phone||selected.restaurant_email)&&<div className="historical-receipt-meta"><span>{selected.restaurant_address}</span><span>{selected.restaurant_phone}</span><span>{selected.restaurant_email}</span></div>}
      <div className="historical-receipt-meta"><span>{selected.order_type==="dine_in"?(selected.table_number||"Dine-in"):"Takeaway"}</span><span>{date(selected.paid_at)}</span><span>Cashier: {selected.cashier_name}</span></div>
      <div className="bill-lines"><div className="bill-line bill-line-head"><span>Item</span><span>Qty</span><span>Unit price</span><span>Total</span></div>{selected.items.map((item,i)=><div className="bill-line" key={i}><span>{item.product_name}</span><span>{item.quantity}</span><span>{money(item.unit_price)}</span><b>{money(item.line_total)}</b></div>)}</div>
      <div className="receipt-summary"><div><span>Subtotal</span><b>Rs. {money(selected.subtotal)}</b></div><div><span>Total paid</span><b>Rs. {money(selected.total_amount)}</b></div><div><span>Payment method</span><b>{selected.payment_method}</b></div><div><span>Cash received</span><b>Rs. {money(selected.amount_received)}</b></div><div><span>Change</span><b>Rs. {money(selected.change_given)}</b></div></div>
      <div className="historical-receipt-actions"><button className="primary-button" onClick={()=>window.print()}>Print receipt</button><button className="filter-button" onClick={()=>setSelected(null)}>Close receipt</button></div>
      <p className="receipt-business-footer">{selected.receipt_footer}</p>
      <small className="bill-footnote">Historical receipt · Original transaction · Read-only</small>
    </section>}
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
  const [categories,setCategories]=useState<ExpenseCategory[]>([]);
  const [expenses,setExpenses]=useState<ExpenseRecord[]>([]);
  const [categoryId,setCategoryId]=useState("");
  const [description,setDescription]=useState("");
  const [amount,setAmount]=useState("");
  const [method,setMethod]=useState("cash");
  const [reference,setReference]=useState("");
  const [newCategory,setNewCategory]=useState("");
  const [search,setSearch]=useState("");
  const [fromDate,setFromDate]=useState("");
  const [toDate,setToDate]=useState("");
  const [loading,setLoading]=useState(true);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const [notice,setNotice]=useState("");
  const isOwner=role==="owner";
  const canRecord=isOwner||role==="cashier";

  async function refresh() {
    setLoading(true);setError("");
    try {
      const [nextCategories,nextExpenses]=await Promise.all([
        apiRequest<ExpenseCategory[]>("/api/v1/expense-categories",undefined,token),
        apiRequest<ExpenseRecord[]>("/api/v1/expenses",undefined,token)
      ]);
      setCategories(nextCategories);setExpenses(nextExpenses);
      setCategoryId(current=>current||nextCategories[0]?.id||"");
    } catch(e) { setError(e instanceof Error?e.message:"Unable to load expenses."); }
    finally { setLoading(false); }
  }
  useEffect(()=>{void refresh();},[token]);

  async function recordExpense(event:FormEvent<HTMLFormElement>) {
    event.preventDefault();setBusy(true);setError("");setNotice("");
    try {
      await apiRequest<ExpenseRecord>("/api/v1/expenses",{
        category_id:categoryId,description,amount,method,receipt_reference:reference
      },token);
      setDescription("");setAmount("");setReference("");
      setNotice("Expense recorded successfully.");await refresh();
    } catch(e) { setError(e instanceof Error?e.message:"Could not record this expense."); }
    finally { setBusy(false); }
  }
  async function addCategory(event:FormEvent<HTMLFormElement>) {
    event.preventDefault();setBusy(true);setError("");setNotice("");
    try {
      const created=await apiRequest<ExpenseCategory>("/api/v1/expense-categories",{name:newCategory},token);
      setCategories(current=>[...current,created].sort((a,b)=>a.name.localeCompare(b.name)));
      setCategoryId(created.id);setNewCategory("");setNotice("Expense category created.");
    } catch(e) { setError(e instanceof Error?e.message:"Could not create category."); }
    finally { setBusy(false); }
  }
  async function cancelExpense(expense:ExpenseRecord) {
    const reason=window.prompt("Enter the reason for cancelling expense #"+expense.expense_number+":");
    if(reason===null)return;
    if(reason.trim().length<5){setError("Please enter a cancellation reason of at least 5 characters.");return;}
    setBusy(true);setError("");setNotice("");
    try {
      await apiRequest<{message:string}>("/api/v1/expenses/"+expense.id+"/cancel",{reason},token);
      setNotice("Expense #"+expense.expense_number+" cancelled.");await refresh();
    } catch(e) { setError(e instanceof Error?e.message:"Could not cancel this expense."); }
    finally { setBusy(false); }
  }

  const money=(value:string)=>Number(value).toLocaleString("en-LK",{minimumFractionDigits:2,maximumFractionDigits:2});
  const date=(value:string)=>new Date(value).toLocaleString("en-LK",{dateStyle:"medium",timeStyle:"short"});
  const filtered=expenses.filter(e=>{
    const day=new Date(e.recorded_at).toISOString().slice(0,10);
    const haystack=[e.expense_number,e.category,e.description,e.method,e.recorded_by,e.status,e.receipt_reference||""].join(" ").toLowerCase();
    return haystack.includes(search.toLowerCase())&&(!fromDate||day>=fromDate)&&(!toDate||day<=toDate);
  });
  const activeTotal=expenses.filter(e=>e.status==="active").reduce((sum,e)=>sum+Number(e.amount),0);
  return <div className="expense-workspace">
    <section className="expense-summary">
      <article><span>Active expenses</span><b>{expenses.filter(e=>e.status==="active").length}</b></article>
      <article><span>Active expense total</span><b>Rs. {activeTotal.toLocaleString("en-LK",{minimumFractionDigits:2})}</b></article>
      <article><span>Cancelled records</span><b>{expenses.filter(e=>e.status==="cancelled").length}</b></article>
    </section>
    {error&&<div className="staff-alert error">{error}</div>}
    {notice&&<div className="staff-alert success">{notice}</div>}
    {canRecord&&<section className="panel expense-form-panel">
      <div className="panel-heading"><div><h2>Record an expense</h2><p>Record restaurant spending with a category and payment method.</p></div></div>
      <form className="expense-form" onSubmit={recordExpense}>
        <label>Category<select required value={categoryId} onChange={e=>setCategoryId(e.target.value)}><option value="">Select category</option>{categories.map(c=><option key={c.id} value={c.id}>{c.name}</option>)}</select></label>
        <label>Description<input required maxLength={1000} value={description} onChange={e=>setDescription(e.target.value)} placeholder="e.g. Vegetables for today's preparation"/></label>
        <label>Amount (LKR)<input required inputMode="decimal" pattern="[0-9]+(\.[0-9]{1,2})?" value={amount} onChange={e=>setAmount(e.target.value)} placeholder="0.00"/></label>
        <label>Payment method<select value={method} onChange={e=>setMethod(e.target.value)}><option value="cash">Cash</option><option value="card">Card</option><option value="bank_transfer">Bank transfer</option><option value="other">Other</option></select></label>
        <label>Receipt reference <span className="optional-label">(optional)</span><input maxLength={160} value={reference} onChange={e=>setReference(e.target.value)} placeholder="Receipt / invoice number"/></label>
        <button className="primary-button" disabled={busy||!categoryId}>{busy?"Saving…":"Record expense"}</button>
      </form>
      {isOwner&&<form className="expense-category-form" onSubmit={addCategory}>
        <label>Add a category<input required maxLength={80} value={newCategory} onChange={e=>setNewCategory(e.target.value)} placeholder="e.g. Utilities"/></label>
        <button className="filter-button" disabled={busy||!newCategory.trim()}>Add category</button>
      </form>}
    </section>}
    <section className="panel expense-history-panel">
      <div className="panel-heading"><div><h2>Expense history</h2><p>Review recorded spending and cancellation details.</p></div><button className="text-button" onClick={()=>void refresh()} disabled={loading}>Refresh ↻</button></div>
      <div className="bill-history-tools">
        <label className="bill-history-search"><Search size={15}/><input value={search} onChange={e=>setSearch(e.target.value)} placeholder="Search category, description, recorder…"/></label>
        <label>From<input type="date" value={fromDate} onChange={e=>setFromDate(e.target.value)}/></label>
        <label>To<input type="date" value={toDate} onChange={e=>setToDate(e.target.value)}/></label>
        <button className="filter-button" onClick={()=>{setSearch("");setFromDate("");setToDate("");}}>Clear filters</button>
      </div>
      <div className="bill-history-count">{loading?"Loading expenses…":filtered.length+" of "+expenses.length+" expense records"}</div>
      {loading?<div className="staff-empty">Loading expenses…</div>:filtered.length===0?<div className="staff-empty">No expenses match your search or date filters.</div>:<div className="bill-history-table-wrap"><table className="bill-history-table expense-table"><thead><tr><th>EXPENSE</th><th>CATEGORY / DESCRIPTION</th><th>RECORDED AT</th><th>RECORDED BY</th><th>METHOD</th><th>AMOUNT</th><th>STATUS</th><th></th></tr></thead><tbody>{filtered.map(e=><tr key={e.id}><td><b>#{e.expense_number}</b>{e.receipt_reference&&<small>Ref: {e.receipt_reference}</small>}</td><td><b>{e.category}</b><small>{e.description}</small>{e.cancellation_reason&&<small className="expense-cancel-reason">Reason: {e.cancellation_reason}</small>}</td><td>{date(e.recorded_at)}</td><td>{e.recorded_by}</td><td>{e.method.replace("_"," ")}</td><td><strong>Rs. {money(e.amount)}</strong></td><td><span className={e.status==="active"?"history-paid-tag":"expense-cancelled-tag"}>{e.status}</span></td><td>{isOwner&&e.status==="active"?<button className="history-view-button" disabled={busy} onClick={()=>void cancelExpense(e)}>Cancel</button>:null}</td></tr>)}</tbody></table></div>}
      <small className="bill-footnote">Expense cancellation is Owner-only and requires a reason. Cancelled records remain in history for audit purposes.</small>
    </section>
  </div>;
}


type CashSession = {
  id: string; business_date: string; opening_cash: string; cash_sales: string;
  cash_expenses: string; expected_closing_cash: string; opened_by: string;
  opened_at: string; closed_by: string | null; actual_closing_cash: string | null;
  variance: string | null; closed_at: string | null;
};

function CashClosing({ token }: { token: string }) {
  const [session,setSession]=useState<CashSession|null>(null);
  const [openingCash,setOpeningCash]=useState("");
  const [actualCash,setActualCash]=useState("");
  const [loading,setLoading]=useState(true);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const [notice,setNotice]=useState("");

  const today=new Date().toLocaleDateString("en-CA",{timeZone:"Asia/Colombo"});
  const isOpen=!!session&&!session.closed_at;
  const closedToday=!!session&&!!session.closed_at&&session.business_date===today;
  const money=(value:string)=>Number(value).toLocaleString("en-LK",{minimumFractionDigits:2,maximumFractionDigits:2});
  const dateTime=(value:string)=>new Date(value).toLocaleString("en-LK",{dateStyle:"medium",timeStyle:"short"});

  async function refresh() {
    setLoading(true);setError("");
    try {
      const result=await apiRequest<CashSession|null>("/api/v1/cash-session",undefined,token);
      setSession(result);
      if(result&&!result.closed_at)setActualCash(result.expected_closing_cash);
    } catch(e) {setError(e instanceof Error?e.message:"Unable to load the cash register.");}
    finally {setLoading(false);}
  }
  useEffect(()=>{void refresh();},[token]);

  async function openRegister(event:FormEvent<HTMLFormElement>) {
    event.preventDefault();setBusy(true);setError("");setNotice("");
    try {
      const result=await apiRequest<CashSession>("/api/v1/cash-sessions",{opening_cash:openingCash},token);
      setSession(result);setActualCash(result.expected_closing_cash);setOpeningCash("");
      setNotice("Cash register opened. Record all cash sales and cash expenses against this session.");
    } catch(e) {setError(e instanceof Error?e.message:"Could not open the cash register.");}
    finally {setBusy(false);}
  }

  async function closeRegister(event:FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if(!session||!isOpen)return;
    if(!window.confirm("Close today's cash register? No further cash sales or cash expenses can be added to this session."))return;
    setBusy(true);setError("");setNotice("");
    try {
      const result=await apiRequest<CashSession>("/api/v1/cash-sessions/"+session.id+"/close",{actual_closing_cash:actualCash},token);
      setSession(result);
      setNotice("Cash register closed. The closing variance has been recorded.");
    } catch(e) {setError(e instanceof Error?e.message:"Could not close the cash register.");}
    finally {setBusy(false);}
  }

  const variance=session?.variance===null||session?.variance===undefined?null:Number(session.variance);
  return <div className="cash-closing-workspace">
    {error&&<div className="staff-alert error">{error}</div>}
    {notice&&<div className="staff-alert success">{notice}</div>}
    {loading?<section className="panel cash-state-panel">Loading cash register…</section>:!session||(!isOpen&&!closedToday)?<section className="panel cash-open-panel">
      <div className="cash-panel-heading"><span className="cash-panel-icon"><Wallet size={22}/></span><div><h2>Open today's cash register</h2><p>Count the starting float in the drawer before accepting cash payments.</p></div></div>
      <form className="cash-open-form" onSubmit={openRegister}>
        <label>Opening cash balance (LKR)<input required inputMode="decimal" pattern="[0-9]+(\.[0-9]{1,2})?" value={openingCash} onChange={e=>setOpeningCash(e.target.value)} placeholder="e.g. 5000.00"/></label>
        <button className="primary-button" disabled={busy}>{busy?"Opening…":"Open cash register"}</button>
      </form>
      <small className="bill-footnote">Business date: {today} (Sri Lanka time). Only one cash register session is allowed per business day.</small>
    </section>:isOpen?<>
      <section className="cash-session-banner">
        <div><span className="cash-live-dot"/> REGISTER OPEN <b>{session.business_date}</b><small>Opened by {session.opened_by} · {dateTime(session.opened_at)}</small></div>
        <button className="text-button" onClick={()=>void refresh()} disabled={busy}>Refresh ↻</button>
      </section>
      <section className="cash-totals-grid">
        <article><span>Opening cash</span><b>Rs. {money(session.opening_cash)}</b></article>
        <article><span>Cash sales</span><b className="cash-positive">+ Rs. {money(session.cash_sales)}</b></article>
        <article><span>Cash expenses</span><b className="cash-negative">− Rs. {money(session.cash_expenses)}</b></article>
        <article className="cash-expected"><span>Expected drawer cash</span><b>Rs. {money(session.expected_closing_cash)}</b></article>
      </section>
      <section className="panel cash-close-panel">
        <div className="panel-heading"><div><h2>Close cash register</h2><p>Count the physical cash in the drawer, then compare it with the expected balance.</p></div></div>
        <form className="cash-close-form" onSubmit={closeRegister}>
          <label>Actual cash counted (LKR)<input required inputMode="decimal" pattern="[0-9]+(\.[0-9]{1,2})?" value={actualCash} onChange={e=>setActualCash(e.target.value)} placeholder="Enter counted cash"/></label>
          <div className="cash-preview-variance"><span>Estimated variance</span><b className={actualCash.trim()&&Number(actualCash)>=0?(Number(actualCash)-Number(session.expected_closing_cash)<0?"cash-negative":"cash-positive"):""}>Rs. {money(String((Number(actualCash)||0)-Number(session.expected_closing_cash)))}</b></div>
          <button className="primary-button" disabled={busy}>{busy?"Closing…":"Confirm daily closing"}</button>
        </form>
        <small className="bill-footnote">A positive variance means extra cash; a negative variance means a shortage. Closing is final for this business date.</small>
      </section>
    </>:<section className="panel cash-closed-panel">
      <div className="cash-panel-heading"><span className="cash-panel-icon"><ReceiptText size={22}/></span><div><h2>Cash register closed</h2><p>Business date {session.business_date} · Closed by {session.closed_by||"Staff"} at {session.closed_at?dateTime(session.closed_at):"—"}</p></div><span className="cash-closed-tag">CLOSED</span></div>
      <section className="cash-totals-grid">
        <article><span>Opening cash</span><b>Rs. {money(session.opening_cash)}</b></article>
        <article><span>Cash sales</span><b className="cash-positive">+ Rs. {money(session.cash_sales)}</b></article>
        <article><span>Cash expenses</span><b className="cash-negative">− Rs. {money(session.cash_expenses)}</b></article>
        <article><span>Expected cash</span><b>Rs. {money(session.expected_closing_cash)}</b></article>
        <article><span>Actual cash counted</span><b>Rs. {money(session.actual_closing_cash||"0")}</b></article>
        <article className="cash-expected"><span>Variance</span><b className={variance!==null&&variance<0?"cash-negative":"cash-positive"}>{variance===null?"—":(variance>0?"+ ":"")+(variance<0?"− ":"")+"Rs. "+money(String(Math.abs(variance)))}</b></article>
      </section>
      <small className="bill-footnote">This business day is closed. A new register session can be opened on the next business day.</small>
    </section>}
  </div>;
}


type ReportData = {
  from: string; to: string; timezone: string;
  summary: { sales: string; bill_count: number; average_bill: string; expenses: string; sales_less_expenses: string };
  daily: { date: string; sales: string; bills: number }[];
  payment_breakdown: { method: string; amount: string; transactions: number }[];
  service_breakdown: { service: string; amount: string; bills: number }[];
  expense_breakdown: { category: string; amount: string; records: number }[];
  cash_sessions: { business_date: string; opening_cash: string; cash_sales: string; cash_expenses: string; expected_closing_cash: string | null; actual_closing_cash: string | null; variance: string | null; closed_at: string | null }[];
  profit_note: string;
};

function Reports({ token }: { token: string }) {
  const today = new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Colombo" });
  const [from,setFrom]=useState(today);
  const [to,setTo]=useState(today);
  const [data,setData]=useState<ReportData|null>(null);
  const [loading,setLoading]=useState(false);
  const [error,setError]=useState("");
  const [notice,setNotice]=useState("");
  const money=(value:string|number)=>Number(value||0).toLocaleString("en-LK",{minimumFractionDigits:2,maximumFractionDigits:2});
  const dateLabel=(value:string)=>new Date(value+"T00:00:00").toLocaleDateString("en-LK",{day:"2-digit",month:"short",year:"numeric"});

  async function loadReport(start=from,end=to) {
    if(!start||!end||start>end){setError("Choose a valid date range. The start date must not be after the end date.");return;}
    setLoading(true);setError("");setNotice("");
    try {
      const result=await apiRequest<ReportData>("/api/v1/reports?from="+encodeURIComponent(start)+"&to="+encodeURIComponent(end),undefined,token);
      setData(result);
    } catch(e) {setError(e instanceof Error?e.message:"Unable to load reports.");}
    finally {setLoading(false);}
  }
  useEffect(()=>{void loadReport(today,today);},[token]);

  function setPeriod(period:"today"|"week"|"month") {
    const d=new Date(today+"T00:00:00");
    if(period==="week") {const day=(d.getDay()+6)%7;d.setDate(d.getDate()-day);}
    if(period==="month") d.setDate(1);
    const start=d.toLocaleDateString("en-CA");
    setFrom(start);setTo(today);void loadReport(start,today);
  }

  function exportCsv() {
    if(!data)return;
    const rows:string[][]=[
      ["F DORA - Restaurant Report"],["From",data.from],["To",data.to],["Timezone",data.timezone],[],
      ["SUMMARY"],["Metric","Value"],["Sales (LKR)",data.summary.sales],["Paid bills",String(data.summary.bill_count)],["Average bill (LKR)",data.summary.average_bill],["Recorded expenses (LKR)",data.summary.expenses],["Sales less expenses (LKR)",data.summary.sales_less_expenses],[],
      ["DAILY SALES"],["Date","Sales (LKR)","Bills"],...data.daily.map(x=>[x.date,x.sales,String(x.bills)]),[],
      ["PAYMENT BREAKDOWN"],["Method","Amount (LKR)","Transactions"],...data.payment_breakdown.map(x=>[x.method,x.amount,String(x.transactions)]),[],
      ["SERVICE BREAKDOWN"],["Service","Amount (LKR)","Bills"],...data.service_breakdown.map(x=>[x.service,x.amount,String(x.bills)]),[],
      ["EXPENSE BREAKDOWN"],["Category","Amount (LKR)","Records"],...data.expense_breakdown.map(x=>[x.category,x.amount,String(x.records)]),[],
      ["CASH CLOSING HISTORY"],["Business date","Opening","Cash sales","Cash expenses","Expected","Actual","Variance","Closed at"],
      ...data.cash_sessions.map(x=>[x.business_date,x.opening_cash,x.cash_sales,x.cash_expenses,x.expected_closing_cash||"",x.actual_closing_cash||"",x.variance||"",x.closed_at||""]),[],
      ["Note",data.profit_note]
    ];
    // Prevent spreadsheet formula injection when CSV cells contain user-controlled text.
    const csvCell=(value:unknown)=>{
      let text=String(value??"");
      if(/^[\s]*[=+\-@]/.test(text))text="'"+text;
      return '"'+text.replace(/"/g,'""')+'"';
    };
    const csv=rows.map(row=>row.map(csvCell).join(",")).join("\r\n");
    const blob=new Blob(["\uFEFF",csv],{type:"text/csv;charset=utf-8"});
    const url=URL.createObjectURL(blob);const link=document.createElement("a");
    link.href=url;link.download="fdora-report-"+data.from+"-to-"+data.to+".csv";link.click();URL.revokeObjectURL(url);
    setNotice("Excel-compatible CSV report exported.");
  }

  function exportXlsx() {
    if (!data) return;
    const workbook = XLSX.utils.book_new();
    const addSheet = (name: string, rows: (string | number)[][]) => {
      const sheet = XLSX.utils.aoa_to_sheet(rows);
      XLSX.utils.book_append_sheet(workbook, sheet, name);
    };
    addSheet("Summary", [
      ["F DORA - Restaurant Report"], ["From", data.from], ["To", data.to], ["Timezone", data.timezone],
      [], ["Metric", "Value"], ["Sales (LKR)", Number(data.summary.sales)],
      ["Paid bills", data.summary.bill_count], ["Average bill (LKR)", Number(data.summary.average_bill)],
      ["Recorded expenses (LKR)", Number(data.summary.expenses)],
      ["Sales less expenses (LKR)", Number(data.summary.sales_less_expenses)], [], ["Note", data.profit_note]
    ]);
    addSheet("Daily Sales", [["Date", "Sales (LKR)", "Bills"], ...data.daily.map(x => [x.date, Number(x.sales), x.bills])]);
    addSheet("Payments", [["Method", "Amount (LKR)", "Transactions"], ...data.payment_breakdown.map(x => [x.method, Number(x.amount), x.transactions])]);
    addSheet("Service", [["Service", "Amount (LKR)", "Bills"], ...data.service_breakdown.map(x => [x.service, Number(x.amount), x.bills])]);
    addSheet("Expenses", [["Category", "Amount (LKR)", "Records"], ...data.expense_breakdown.map(x => [x.category, Number(x.amount), x.records])]);
    addSheet("Cash Closing", [
      ["Business date", "Opening", "Cash sales", "Cash expenses", "Expected", "Actual", "Variance", "Closed at"],
      ...data.cash_sessions.map(x => [x.business_date, Number(x.opening_cash), Number(x.cash_sales), Number(x.cash_expenses),
        x.expected_closing_cash === null ? "" : Number(x.expected_closing_cash),
        x.actual_closing_cash === null ? "" : Number(x.actual_closing_cash),
        x.variance === null ? "" : Number(x.variance), x.closed_at || ""])
    ]);
    XLSX.writeFile(workbook, `fdora-report-${data.from}-to-${data.to}.xlsx`);
    setNotice("Excel workbook exported.");
  }

  const maxDaily=Math.max(1,...(data?.daily.map(x=>Number(x.sales))||[]));
  return <div className="reports-workspace">
    <section className="panel reports-filter">
      <div className="reports-heading"><div><h2>Financial reports</h2><p>Sales, payment methods, expenses and cash register performance.</p></div><CalendarDays size={22}/></div>
      <div className="reports-periods">
        <button type="button" onClick={()=>setPeriod("today")}>Today</button>
        <button type="button" onClick={()=>setPeriod("week")}>This week</button>
        <button type="button" onClick={()=>setPeriod("month")}>This month</button>
      </div>
      <form className="reports-date-form" onSubmit={e=>{e.preventDefault();void loadReport();}}>
        <label>From date<input type="date" value={from} max={today} onChange={e=>setFrom(e.target.value)}/></label>
        <label>To date<input type="date" value={to} min={from} max={today} onChange={e=>setTo(e.target.value)}/></label>
        <button className="primary-button" disabled={loading}>{loading?"Loading…":"Apply filters"}</button>
      </form>
      <div className="reports-export-actions">
        <button className="staff-quiet-button" onClick={exportCsv} disabled={!data}><Download size={14}/> Export for Excel (CSV)</button>
        <button className="staff-quiet-button" onClick={exportXlsx} disabled={!data}><Download size={14}/> Export Excel (.xlsx)</button>
        <button className="staff-quiet-button" onClick={()=>window.print()} disabled={!data}><Printer size={14}/> Print / Save PDF</button>
      </div>
      <small className="bill-footnote">All reporting dates use Sri Lanka time (Asia/Colombo).</small>
    </section>
    {error&&<div className="staff-alert error">{error}</div>}
    {notice&&<div className="staff-alert success">{notice}</div>}
    {!data&&!loading?<section className="panel staff-empty">Select a date range to view reports.</section>:null}
    {data&&<>
      <div className="reports-range-label">REPORT PERIOD · {dateLabel(data.from)} — {dateLabel(data.to)}</div>
      <section className="reports-kpis">
        <article><span>Total paid sales</span><b>Rs. {money(data.summary.sales)}</b><small>{data.summary.bill_count} paid bills</small></article>
        <article><span>Average bill value</span><b>Rs. {money(data.summary.average_bill)}</b><small>Per paid bill</small></article>
        <article><span>Recorded expenses</span><b>Rs. {money(data.summary.expenses)}</b><small>Active expense records</small></article>
        <article className="reports-balance"><span>Sales less expenses</span><b>Rs. {money(data.summary.sales_less_expenses)}</b><small>Operating estimate only</small></article>
      </section>
      <div className="reports-two-column">
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Daily sales</h2><p>Paid bill totals by Sri Lankan business date</p></div></div>
          {data.daily.length===0?<div className="staff-empty">No paid sales in this period.</div>:<div className="reports-bars">{data.daily.map(day=><div className="reports-bar-row" key={day.date}><span>{dateLabel(day.date)}</span><div><i style={{width:Math.max(2,Number(day.sales)/maxDaily*100)+"%"}}/></div><b>Rs. {money(day.sales)}</b><small>{day.bills} bills</small></div>)}</div>}
        </section>
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Payment methods</h2><p>Collected payments by method</p></div></div>
          {data.payment_breakdown.length===0?<div className="staff-empty">No payment records.</div>:<div className="reports-breakdown">{data.payment_breakdown.map(x=><div key={x.method}><span>{x.method.replace("_"," ")}</span><b>Rs. {money(x.amount)}</b><small>{x.transactions} transactions</small></div>)}</div>}
        </section>
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Dine-in vs takeaway</h2><p>Sales split by service type</p></div></div>
          {data.service_breakdown.length===0?<div className="staff-empty">No service sales.</div>:<div className="reports-breakdown">{data.service_breakdown.map(x=><div key={x.service}><span>{x.service.replace("_"," ")}</span><b>Rs. {money(x.amount)}</b><small>{x.bills} bills</small></div>)}</div>}
        </section>
        <section className="panel reports-panel">
          <div className="panel-heading"><div><h2>Expenses by category</h2><p>Cancelled expenses are excluded</p></div></div>
          {data.expense_breakdown.length===0?<div className="staff-empty">No active expenses.</div>:<div className="reports-breakdown">{data.expense_breakdown.map(x=><div key={x.category}><span>{x.category}</span><b>Rs. {money(x.amount)}</b><small>{x.records} records</small></div>)}</div>}
        </section>
      </div>
      <section className="panel reports-panel reports-cash-panel">
        <div className="panel-heading"><div><h2>Cash closing history</h2><p>Daily drawer reconciliation and variance</p></div></div>
        {data.cash_sessions.length===0?<div className="staff-empty">No cash register sessions in this period.</div>:<div className="bill-history-table-wrap"><table className="bill-history-table reports-cash-table"><thead><tr><th>BUSINESS DATE</th><th>OPENING</th><th>CASH SALES</th><th>CASH EXPENSES</th><th>EXPECTED</th><th>ACTUAL</th><th>VARIANCE</th><th>STATUS</th></tr></thead><tbody>{data.cash_sessions.map((x,i)=><tr key={x.business_date+"-"+i}><td><b>{x.business_date}</b></td><td>Rs. {money(x.opening_cash)}</td><td>Rs. {money(x.cash_sales)}</td><td>Rs. {money(x.cash_expenses)}</td><td>Rs. {money(x.expected_closing_cash||"0")}</td><td>{x.actual_closing_cash===null?"—":"Rs. "+money(x.actual_closing_cash)}</td><td><strong className={Number(x.variance||0)<0?"cash-negative":"cash-positive"}>{x.variance===null?"—":"Rs. "+money(x.variance)}</strong></td><td>{x.closed_at?"Closed":"Open"}</td></tr>)}</tbody></table></div>}
      </section>
      <p className="reports-disclaimer">{data.profit_note}</p>
    </>}
  </div>;
}



type RestaurantProfile = {restaurant_name:string;address:string;phone:string;email:string;receipt_footer:string;updated_at:string};
type EmailDeliverySettings = {enabled:boolean;recipient_email:string;send_time:string;timezone_name:string;smtp_host:string;smtp_port:number;smtp_username:string;sender_email:string;smtp_security:string;updated_at:string};
type EmailDeliveryJob = {id:string;business_date:string;recipient_email:string;status:string;attempt_count:number;next_attempt_at:string;sent_at:string|null;last_error:string|null;created_at:string};
type BackupResult = {filename:string;path:string;size_bytes:number;created_at_epoch:number};
type SystemDiagnostics = {database_name:string;server_version:string;schema_version:number;api_host:string;pg_dump_available:boolean;pg_restore_available:boolean};

function SettingsWorkspace({token}:{token:string}) {
  const [profile,setProfile]=useState<RestaurantProfile>({restaurant_name:"F DORA Restaurant",address:"",phone:"",email:"",receipt_footer:"Thank you for dining with us!",updated_at:""});
  const [loading,setLoading]=useState(true);
  const [saving,setSaving]=useState(false);
  const [backingUp,setBackingUp]=useState(false);
  const [error,setError]=useState("");
  const [message,setMessage]=useState("");
  const [backup,setBackup]=useState<BackupResult|null>(null);
  const [diagnostics,setDiagnostics]=useState<SystemDiagnostics|null>(null);
  const [confirmBackup,setConfirmBackup]=useState(false);
  const [emailSettings,setEmailSettings]=useState<EmailDeliverySettings>({enabled:false,recipient_email:"",send_time:"20:00",timezone_name:"Asia/Colombo",smtp_host:"",smtp_port:587,smtp_username:"",sender_email:"",smtp_security:"starttls",updated_at:""});
  const [emailJobs,setEmailJobs]=useState<EmailDeliveryJob[]>([]);
  const [savingEmail,setSavingEmail]=useState(false);
  const [smtpPassword,setSmtpPassword]=useState("");
  const [savingSmtpPassword,setSavingSmtpPassword]=useState(false);
  const [testingSmtp,setTestingSmtp]=useState(false);
  const moneySize=(bytes:number)=>bytes<1024*1024?(bytes/1024).toFixed(1)+" KB":(bytes/1024/1024).toFixed(2)+" MB";
  useEffect(()=>{
    let active=true;
    Promise.all([
      apiRequest<RestaurantProfile>("/api/v1/settings/restaurant",undefined,token),
      apiRequest<SystemDiagnostics>("/api/v1/admin/diagnostics",undefined,token),
      apiRequest<EmailDeliverySettings>("/api/v1/settings/email-delivery",undefined,token),
      apiRequest<EmailDeliveryJob[]>("/api/v1/admin/email-delivery/jobs",undefined,token)
    ]).then(([value,health,emailConfig,jobs])=>{if(active){setProfile(value);setDiagnostics(health);setEmailSettings(emailConfig);setEmailJobs(jobs);}})
      .catch(e=>{if(active)setError(e instanceof Error?e.message:"Could not load settings or diagnostics.");})
      .finally(()=>{if(active)setLoading(false);});
    return ()=>{active=false;};
  },[token]);

  async function saveProfile(event:FormEvent<HTMLFormElement>){
    event.preventDefault();setSaving(true);setError("");setMessage("");
    try{
      const saved=await apiRequest<RestaurantProfile>("/api/v1/settings/restaurant",profile,token,"PATCH");
      setProfile(saved);setMessage("Restaurant profile saved successfully.");
    }catch(e){setError(e instanceof Error?e.message:"Could not save restaurant settings.");}
    finally{setSaving(false);}
  }
  async function saveEmailSettings(event:FormEvent<HTMLFormElement>){
    event.preventDefault();setSavingEmail(true);setError("");setMessage("");
    try{
      const saved=await apiRequest<EmailDeliverySettings>("/api/v1/settings/email-delivery",emailSettings,token,"PATCH");
      setEmailSettings(saved);setMessage("SMTP connection details and daily schedule saved. Use “Send test email” to verify delivery.");
    }catch(e){setError(e instanceof Error?e.message:"Could not save daily email settings.");}
    finally{setSavingEmail(false);}
  }
  async function saveSmtpPassword(){
    if(!smtpPassword){setError("Enter the SMTP password first.");return;}
    setSavingSmtpPassword(true);setError("");setMessage("");
    try{
      const invoke=tauriCore()?.invoke;
      if(!invoke)throw new Error("Secure credential storage is available only in the installed F DORA desktop app.");
      await invoke("save_smtp_credential",{password:smtpPassword});
      setSmtpPassword("");setMessage("SMTP password saved securely in Windows Credential Manager. It was not sent to the API or database.");
    }catch(e){setError(e instanceof Error?e.message:"Could not save the SMTP password.");}
    finally{setSavingSmtpPassword(false);}
  }
  async function testSmtp(){
    setTestingSmtp(true);setError("");setMessage("");
    try{
      const invoke=tauriCore()?.invoke;
      if(!invoke)throw new Error("SMTP testing is available only in the installed F DORA desktop app.");
      const output=await invoke<string>("test_smtp_connection");
      try{const parsed=JSON.parse(output) as {ok?:boolean;message?:string;error?:string};
        if(parsed.ok){setMessage(parsed.message||"Test email sent successfully.");}else{setError(parsed.error||"The test email could not be sent.");}
      }catch{setMessage("Test email sent successfully.");}
    }catch(e){
      const raw=e instanceof Error?e.message:String(e);
      try{const parsed=JSON.parse(raw) as {ok?:boolean;error?:string};setError(parsed.error||"The test email could not be sent.");}
      catch{setError(raw||"The test email could not be sent.");}
    }finally{setTestingSmtp(false);}
  }
  async function createBackup(){
    setBackingUp(true);setError("");setMessage("");setConfirmBackup(false);
    try{
      const result=await apiRequest<BackupResult>("/api/v1/admin/backups",{},token);
      setBackup(result);setMessage("Database backup created and saved successfully.");
    }catch(e){setError(e instanceof Error?e.message:"Backup failed. Check that PostgreSQL command-line tools are installed.");}
    finally{setBackingUp(false);}
  }
  return <div className="settings-workspace">
    {error&&<div className="staff-alert error">{error}</div>}
    {message&&<div className="staff-alert success">{message}</div>}
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Restaurant profile</h2><p>These details identify your restaurant on printed receipts.</p></div><Settings size={20}/></div>
      {loading?<div className="staff-empty">Loading restaurant settings…</div>:<form className="settings-form" onSubmit={saveProfile}>
        <label>Restaurant name<input required maxLength={120} value={profile.restaurant_name} onChange={e=>setProfile({...profile,restaurant_name:e.target.value})} placeholder="F DORA Restaurant"/></label>
        <label>Contact number<input maxLength={40} value={profile.phone} onChange={e=>setProfile({...profile,phone:e.target.value})} placeholder="+94 …"/></label>
        <label>Email address<input type="email" maxLength={254} value={profile.email} onChange={e=>setProfile({...profile,email:e.target.value})} placeholder="restaurant@example.com"/></label>
        <label className="settings-wide">Restaurant address<textarea maxLength={500} rows={2} value={profile.address} onChange={e=>setProfile({...profile,address:e.target.value})} placeholder="Street, town, Sri Lanka"/></label>
        <label className="settings-wide">Receipt footer<textarea maxLength={300} rows={2} value={profile.receipt_footer} onChange={e=>setProfile({...profile,receipt_footer:e.target.value})} placeholder="Thank you for dining with us!"/></label>
        <div className="settings-form-actions"><small>Last updated: {profile.updated_at?new Date(profile.updated_at).toLocaleString("en-LK"):"Not yet updated"}</small><button className="primary-button" disabled={saving}>{saving?"Saving…":"Save restaurant profile"}</button></div>
      </form>}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Daily report email</h2><p>Configure the report recipient and scheduled send time. Time zone: Sri Lanka (Asia/Colombo).</p></div><Bell size={20}/></div>
      <form className="settings-form" onSubmit={saveEmailSettings}>
        <label className="settings-wide">Report recipient email<input type="email" maxLength={254} value={emailSettings.recipient_email} onChange={e=>setEmailSettings({...emailSettings,recipient_email:e.target.value})} placeholder="owner@example.com"/></label>
        <label>Daily send time<input type="time" required value={emailSettings.send_time} onChange={e=>setEmailSettings({...emailSettings,send_time:e.target.value})}/></label>
        <label>SMTP server<input value={emailSettings.smtp_host} onChange={e=>setEmailSettings({...emailSettings,smtp_host:e.target.value})} placeholder="smtp.gmail.com" autoComplete="off"/></label>
        <label>SMTP port<input type="number" min={1} max={65535} value={emailSettings.smtp_port} onChange={e=>setEmailSettings({...emailSettings,smtp_port:Number(e.target.value)})}/></label>
        <label>SMTP username<input value={emailSettings.smtp_username} onChange={e=>setEmailSettings({...emailSettings,smtp_username:e.target.value})} placeholder="mailbox username" autoComplete="off"/></label>
        <label>Sender email<input type="email" maxLength={254} value={emailSettings.sender_email} onChange={e=>setEmailSettings({...emailSettings,sender_email:e.target.value})} placeholder="reports@example.com"/></label>
        <label>Connection security<select value={emailSettings.smtp_security} onChange={e=>setEmailSettings({...emailSettings,smtp_security:e.target.value})}><option value="starttls">STARTTLS (usually port 587)</option><option value="tls">Implicit TLS (usually port 465)</option></select></label>
        <label className="settings-check"><input type="checkbox" checked={emailSettings.enabled} onChange={e=>setEmailSettings({...emailSettings,enabled:e.target.checked})}/> Enable scheduled daily reports</label>
        <div className="settings-form-actions"><small>Schedule timezone: {emailSettings.timezone_name}. SMTP password is not stored in the database.</small><button className="primary-button" disabled={savingEmail}>{savingEmail?"Saving…":"Save email settings"}</button></div>
      </form>
      <div className="settings-form" style={{marginTop:16}}>
        <label className="settings-wide">SMTP password<input type="password" value={smtpPassword} onChange={e=>setSmtpPassword(e.target.value)} autoComplete="new-password" maxLength={4096} placeholder="Enter mailbox or app password"/></label>
        <div className="settings-form-actions"><small>Password is sent only to the desktop's secure credential command and saved for the current Windows user.</small><button type="button" className="primary-button" disabled={savingSmtpPassword||!smtpPassword} onClick={saveSmtpPassword}>{savingSmtpPassword?"Saving securely…":"Save SMTP password securely"}</button></div>
      </div>
      <div className="settings-form-actions" style={{justifyContent:"flex-start"}}>
        <button type="button" className="staff-quiet-button" disabled={testingSmtp} onClick={testSmtp}>{testingSmtp?"Sending test email…":"Send test email"}</button>
        <small>Sends a short test message using the saved SMTP settings and password.</small>
      </div>
      <div className="backup-warning"><b>Email delivery is live</b><p>Daily reports are queued in the database and delivered to the configured recipient with an Excel workbook and, when Windows fonts are available, a PDF summary. Reports send while the app is open; to also deliver when the window is closed, register the background delivery task once by running <code>scripts/register-email-task.ps1</code> from an installed copy of the app. If the PC is powered off at the scheduled time, delivery resumes after it starts again.</p></div>
      <div className="panel-heading"><div><h3>Recent delivery history</h3><p>Latest 50 queued report jobs.</p></div></div>
      {emailJobs.length===0?<div className="staff-empty">No report delivery jobs yet.</div>:<div className="staff-table-wrap"><table className="staff-table"><thead><tr><th>Business date</th><th>Recipient</th><th>Status</th><th>Attempts</th><th>Last error</th></tr></thead><tbody>{emailJobs.map(job=><tr key={job.id}><td>{job.business_date}</td><td>{job.recipient_email}</td><td><span className="role-pill">{job.status}</span></td><td>{job.attempt_count}</td><td>{job.last_error||"—"}</td></tr>)}</tbody></table></div>}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>System diagnostics</h2><p>Local database and backup-tool availability.</p></div><Activity size={20}/></div>
      {!diagnostics?<div className="staff-empty">Diagnostics are unavailable until the database connection is healthy.</div>:<div className="backup-info-grid">
        <div><b>Database connection</b><span className="diagnostic-good">Connected · {diagnostics.database_name}</span></div>
        <div><b>PostgreSQL version</b><span>{diagnostics.server_version}</span></div>
        <div><b>Database schema</b><span>Migration version {diagnostics.schema_version}</span></div>
        <div><b>API binding</b><span>{diagnostics.api_host}</span></div>
        <div><b>Backup utility</b><span className={diagnostics.pg_dump_available?"diagnostic-good":"diagnostic-bad"}>{diagnostics.pg_dump_available?"pg_dump available":"pg_dump not found"}</span></div>
        <div><b>Restore verifier</b><span className={diagnostics.pg_restore_available?"diagnostic-good":"diagnostic-bad"}>{diagnostics.pg_restore_available?"pg_restore available":"pg_restore not found"}</span></div>
      </div>}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Database backup</h2><p>Create a full PostgreSQL backup of F DORA data.</p></div><Download size={20}/></div>
      <div className="backup-info-grid">
        <div><b>Automatic backup location</b><span>Documents / F DORA Backups</span></div>
        <div><b>Backup format</b><span>PostgreSQL custom archive (.dump)</span></div>
        <div><b>Database credentials</b><span>Read from the running local API environment; never displayed here</span></div>
      </div>
      <div className="backup-warning"><b>Keep backups safe</b><p>Backup archives are not encrypted and contain sensitive business records and authentication hashes. Restrict access, and copy them to an encrypted external drive or trusted encrypted storage. A backup stored only on this computer will not protect you if the drive fails.</p></div>
      {confirmBackup?<div className="backup-confirm"><span>Create a new full database backup now?</span><button className="primary-button" onClick={createBackup} disabled={backingUp}>{backingUp?"Creating…":"Confirm backup"}</button><button className="staff-quiet-button" onClick={()=>setConfirmBackup(false)}>Cancel</button></div>:<button className="primary-button" onClick={()=>setConfirmBackup(true)} disabled={backingUp}>{backingUp?"Creating backup…":"Create database backup"}</button>}
      {backup&&<div className="backup-result"><b><Activity size={15}/> Latest backup created</b><span>{backup.filename}</span><small>{moneySize(backup.size_bytes)} · {new Date(backup.created_at_epoch*1000).toLocaleString("en-LK")}</small><code>{backup.path}</code></div>}
    </section>
    <section className="panel settings-panel">
      <div className="panel-heading"><div><h2>Restore and recovery</h2><p>Recovery procedures for a damaged or replaced computer.</p></div><Activity size={20}/></div>
      <ol className="recovery-steps">
        <li>Install PostgreSQL and F DORA on the replacement or repaired computer.</li>
        <li>Keep a separate copy of the current database before attempting recovery.</li>
        <li>Use the matching PostgreSQL <code>pg_restore</code> tool to restore a verified <code>.dump</code> archive into a dedicated F DORA database.</li>
        <li>Reconnect F DORA to the restored database and verify users, products, bills, expenses and cash sessions before opening for business.</li>
      </ol>
      <div className="backup-warning"><b>Restore is not automated in this release.</b><p>Do not overwrite a live database by running an unfamiliar restore command. Follow the recovery guide and have an administrator verify the target database first.</p></div>
    </section>
  </div>;
}

function Dashboard({token,role,onNavigate}:{token:string;role:string;onNavigate:(section:Section)=>void}) {
  const today=new Date().toLocaleDateString("en-CA",{timeZone:"Asia/Colombo"});
  const [data,setData]=useState<ReportData|null>(null);
  const [loading,setLoading]=useState(true);
  const [error,setError]=useState("");
  const money=(value:string)=>Number(value||0).toLocaleString("en-LK",{minimumFractionDigits:2,maximumFractionDigits:2});
  useEffect(()=>{
    if(role==="waiter"){setLoading(false);return;}
    let active=true;
    apiRequest<ReportData>("/api/v1/reports?from="+today+"&to="+today,undefined,token)
      .then(result=>{if(active)setData(result);})
      .catch(e=>{if(active)setError(e instanceof Error?e.message:"Unable to load today's figures.");})
      .finally(()=>{if(active)setLoading(false);});
    return ()=>{active=false;};
  },[token,today,role]);
  if(role==="waiter")return <section className="panel placeholder-panel"><div className="placeholder-icon"><ChefHat size={28}/></div><h2>Welcome to F DORA</h2><p>Your service workspace is ready. Create orders and check table availability from the navigation.</p></section>;
  return <div className="dashboard-live">
    {error&&<div className="staff-alert error">{error}</div>}
    <div className="stats-grid">
      <article className="stat-card"><div className="stat-top"><span>Today’s paid sales</span><span className="stat-icon red"><CircleDollarSign size={19}/></span></div><strong>{loading?"—":"Rs. "+money(data?.summary.sales||"0")}</strong><small className="neutral">{loading?"Loading live totals":(data?.summary.bill_count||0)+" paid bills today"}</small></article>
      <article className="stat-card"><div className="stat-top"><span>Paid bills</span><span className="stat-icon gold"><ClipboardList size={19}/></span></div><strong>{loading?"—":data?.summary.bill_count||0}</strong><small className="neutral">Completed and paid transactions</small></article>
      <article className="stat-card"><div className="stat-top"><span>Recorded expenses</span><span className="stat-icon blue"><Wallet size={19}/></span></div><strong>{loading?"—":"Rs. "+money(data?.summary.expenses||"0")}</strong><small className="neutral">Active expenses today</small></article>
      <article className="stat-card"><div className="stat-top"><span>Sales less expenses</span><span className="stat-icon green"><TrendingUp size={19}/></span></div><strong>{loading?"—":"Rs. "+money(data?.summary.sales_less_expenses||"0")}</strong><small className="neutral">Operating estimate, not net profit</small></article>
    </div>
    <div className="content-grid">
      <section className="panel orders-panel">
        <div className="panel-heading"><div><h2>Today’s sales breakdown</h2><p>Paid sales by dine-in and takeaway service</p></div><button className="text-button" onClick={()=>onNavigate("Reports")}>View reports →</button></div>
        {loading?<div className="staff-empty">Loading sales data…</div>:!data||data.service_breakdown.length===0?<div className="staff-empty">No paid sales recorded today.</div>:<div className="dashboard-service-list">{data.service_breakdown.map(item=><div key={item.service}><span>{item.service.replace("_"," ")}</span><b>Rs. {money(item.amount)}</b><small>{item.bills} paid bills</small></div>)}</div>}
      </section>
      <section className="panel quick-panel">
        <div className="panel-heading"><div><h2>Quick actions</h2><p>Common tasks at a glance</p></div></div>
        <div className="quick-actions">
          <button onClick={()=>onNavigate("Point of Sale")}><span className="quick-icon red"><ShoppingBag size={19}/></span><span><b>New order</b><small>Create a dine-in or takeaway order</small></span><span className="quick-arrow">→</span></button>
          <button onClick={()=>onNavigate("Tables")}><span className="quick-icon gold"><Table2 size={19}/></span><span><b>Manage tables</b><small>View table availability</small></span><span className="quick-arrow">→</span></button>
          {role==="owner"&&<button onClick={()=>onNavigate("Products")}><span className="quick-icon green"><Coffee size={19}/></span><span><b>Manage products</b><small>Update menu and prices</small></span><span className="quick-arrow">→</span></button>}
          <button onClick={()=>onNavigate("Expenses")}><span className="quick-icon blue"><CreditCard size={19}/></span><span><b>Add expense</b><small>Record a restaurant expense</small></span><span className="quick-arrow">→</span></button>
        </div>
      </section>
    </div>
    <div className="dashboard-live-footer"><span><Activity size={14}/> Live database figures</span><span>Business date: {today} · Asia/Colombo</span><button className="text-button" onClick={()=>onNavigate("Reports")}>Open financial reports →</button></div>
  </div>;
}

function App() {
  const [auth, setAuth] = useState<{ token: string; user: AuthUser } | null>(null);
  const [restoring, setRestoring] = useState(true);
  const [active, setActive] = useState<Section>("Dashboard");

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
    // Persist the session token in Windows Credential Manager (OS-protected
    // storage) so the session survives restarts of the app and the PC.
    void tauriCore()?.invoke("save_auth_token", { token }).catch(() => {});
  };

  const signOut = () => {
    setAuth(null);
    void tauriCore()?.invoke("clear_auth_token").catch(() => {});
  };

  if (restoring) return <div className="auth-screen"><section className="auth-card"><div className="auth-brand"><span className="auth-brand-icon"><ChefHat size={27} /></span><div><b>F DORA</b><small>RESTAURANT POS</small></div></div><div className="auth-message">Restoring your saved session…</div></section></div>;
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
      sectionContent = <PointOfSale token={auth.token} />;
      break;
    case "Tables":
      sectionContent = <TableManagement token={auth.token} role={auth.user.role} />;
      break;
    case "Orders":
      sectionContent = <OrderManagement token={auth.token} role={auth.user.role} />;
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
      sectionContent = auth.user.role === "owner" ? <SettingsWorkspace token={auth.token} /> : null;
      break;
    case "Dashboard":
      sectionContent = <Dashboard token={auth.token} role={auth.user.role} onNavigate={setActive} />;
      break;
    default:
      sectionContent = <section className="panel placeholder-panel"><div className="placeholder-icon"><ChefHat size={28} /></div><h2>{active} workspace</h2><p>This module is part of the implementation plan. Its screens and backend workflows will be added in the next development stages.</p><span className="coming-tag">MODULE IN DEVELOPMENT</span></section>;
  }


  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark"><ChefHat size={25} /></div>
          <div><strong>F DORA</strong><span>RESTAURANT POS</span></div>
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
          <div className="breadcrumb"><span>F DORA</span><b>/</b>{active}</div>
          <div className="top-actions">
            <div className="date-chip"><Clock3 size={15} /> {new Date().toLocaleDateString("en-LK", { weekday: "long", day: "2-digit", month: "long", year: "numeric" })}</div>
            <button className="icon-button" aria-label="Notifications"><Bell size={18} /><i /></button>
            <div className="top-avatar">{auth.user.display_name.slice(0, 2).toUpperCase()}</div>
          </div>
        </header>

        <section className="page-content">
          <div className="welcome-row">
            <div><div className="eyebrow">RESTAURANT OVERVIEW</div><h1>{active === "Dashboard" ? `Welcome, ${auth.user.display_name}` : active}</h1><p>{active === "Dashboard" ? "Here’s what’s happening at your restaurant today." : "Your restaurant operations, all in one place."}</p></div>
            <button className="primary-button" onClick={() => setActive("Point of Sale")}><Plus size={17} /> New order</button>
          </div>

          {sectionContent}
          <footer>© 2026 F DORA Restaurant POS <span>Designed for simple, reliable restaurant operations.</span></footer>
        </section>
      </main>
    </div>
  );
}

export default App;
