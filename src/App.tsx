import { useEffect, useState, type FormEvent } from "react";
import {
  Activity, Bell, ChefHat, ChevronDown, CircleDollarSign, ClipboardList,
  Clock3, Coffee, CreditCard, LayoutDashboard, Package,
  Plus, Search, Settings, ShoppingBag, Table2, TrendingUp, Wallet, Users, Globe2, ShieldCheck
} from "lucide-react";


type AuthUser = { id: string; display_name: string; username: string; role: string };
type AuthResult = { access_token: string; must_change_password: boolean; user: AuthUser };
type SetupCredentials = { username: string; temporary_password: string; recovery_key: string; recovery_email: string; message: string; warning: string };
const API_BASE = "http://127.0.0.1:8787";

async function apiRequest<T>(path: string, body?: unknown, token?: string): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { "Content-Type": "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
    ...(body === undefined ? {} : { body: JSON.stringify(body) })
  });
  if (!response.ok) {
    if (response.status === 409) throw new Error("F DORA has already been initialized. Please log in.");
    if (response.status === 401) throw new Error("The username, password or recovery key is incorrect.");
    if (response.status === 403) throw new Error("This account is not allowed to perform this action.");
    if (response.status === 423) throw new Error("This account is temporarily locked. Please wait 15 minutes.");
    if (response.status === 503) throw new Error("The local database is not ready. Please restart F DORA.");
    throw new Error(`Request failed (${response.status}). Check that the local F DORA service is running.`);
  }
  return response.json() as Promise<T>;
}

function AuthGate({ onAuthenticated }: { onAuthenticated: (token: string, user: AuthUser) => void }) {
  const [screen, setScreen] = useState<"checking" | "setup" | "credentials" | "login" | "change" | "recover">("checking");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [credentials, setCredentials] = useState<SetupCredentials | null>(null);
  const [pendingToken, setPendingToken] = useState("");
  const [login, setLogin] = useState({ username: "owner", password: "" });
  const [email, setEmail] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [recovery, setRecovery] = useState({ username: "owner", recovery_key: "" });

  useEffect(() => {
    apiRequest<{ initialized: boolean }>("/api/v1/auth/setup-status")
      .then(result => setScreen(result.initialized ? "login" : "setup"))
      .catch(err => { setError(err instanceof Error ? err.message : "Unable to connect to F DORA."); setScreen("login"); });
  }, []);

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
    setLogin(value => ({ ...value, password: newPassword }));
    setNewPassword(""); setConfirmPassword(""); setPendingToken(""); setScreen("login");
    setError("Password changed. Please sign in again with your new password.");
  }

  async function resetPassword() {
    if (newPassword.length < 12) throw new Error("Use at least 12 characters for your new password.");
    if (newPassword !== confirmPassword) throw new Error("The new passwords do not match.");
    await apiRequest<{ message: string }>("/api/v1/auth/recover", { username: recovery.username, recovery_key: recovery.recovery_key, new_password: newPassword });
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

\ntype Section = "Dashboard" | "Point of Sale" | "Tables" | "Orders" | "Products" | "Expenses" | "Reports" | "Staff & Usage" | "Settings";

const navigation: { label: Section; icon: typeof LayoutDashboard }[] = [
  { label: "Dashboard", icon: LayoutDashboard },
  { label: "Point of Sale", icon: ShoppingBag },
  { label: "Tables", icon: Table2 },
  { label: "Orders", icon: ClipboardList },
  { label: "Products", icon: Package },
  { label: "Expenses", icon: Wallet },
  { label: "Reports", icon: TrendingUp },
  { label: "Staff & Usage", icon: Users },
  { label: "Settings", icon: Settings }
];

const recentOrders = [
  { id: "#FD-1048", type: "Dine-in", table: "Table 04", items: "Chicken Kottu, Lime Juice", total: "Rs. 2,450.00", status: "Preparing", time: "09:42 AM" },
  { id: "#FD-1047", type: "Takeaway", table: "Takeaway", items: "Egg Rice, Water", total: "Rs. 1,350.00", status: "Ready", time: "09:28 AM" },
  { id: "#FD-1046", type: "Dine-in", table: "Table 02", items: "Seafood Fried Rice", total: "Rs. 2,800.00", status: "Served", time: "09:14 AM" },
  { id: "#FD-1045", type: "Dine-in", table: "Table 07", items: "Cheese Kottu, Iced Coffee", total: "Rs. 2,100.00", status: "Preparing", time: "08:56 AM" }
];

function App() {
  const [active, setActive] = useState<Section>("Dashboard");
  const [query, setQuery] = useState("");

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark"><ChefHat size={25} /></div>
          <div><strong>F DORA</strong><span>RESTAURANT POS</span></div>
        </div>
        <div className="workspace-label">WORKSPACE</div>
        <nav className="nav-list">
          {navigation.map(({ label, icon: Icon }) => (
            <button key={label} className={active === label ? "nav-item active" : "nav-item"} onClick={() => setActive(label)}>
              <Icon size={18} strokeWidth={1.8} /><span>{label}</span>
              {label === "Orders" && <i className="nav-count">4</i>}
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <div className="connection"><span className="connection-dot" /><div><b>Preview mode</b><small>Sample data only</small></div></div>
          <button className="profile" onClick={() => setAuth(null)} title="Sign out"><div className="avatar">{auth.user.display_name.slice(0, 2).toUpperCase()}</div><div><b>{auth.user.display_name}</b><small>{auth.user.role} account</small></div><ChevronDown size={16} /></button>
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
            <div><div className="eyebrow">RESTAURANT OVERVIEW</div><h1>{active === "Dashboard" ? "Good morning, Admin" : active}</h1><p>{active === "Dashboard" ? "Here’s what’s happening at your restaurant today." : "Your restaurant operations, all in one place."}</p></div>
            <button className="primary-button" onClick={() => setActive("Point of Sale")}><Plus size={17} /> New order</button>
          </div>

          {active === "Dashboard" ? (
            <>
              <div className="preview-notice"><strong>Development preview</strong><span>Dashboard figures and recent orders are sample data. Live database integration is not connected yet.</span></div>
              <div className="stats-grid">
                <article className="stat-card"><div className="stat-top"><span>Today’s sales</span><span className="stat-icon red"><CircleDollarSign size={19} /></span></div><strong>Rs. 48,250.00</strong><small className="positive"><TrendingUp size={13} /> 12.8% <em>vs yesterday</em></small><div className="sparkline red-line"><span /><span /><span /><span /><span /><span /><span /><span /></div></article>
                <article className="stat-card"><div className="stat-top"><span>Total orders</span><span className="stat-icon gold"><ClipboardList size={19} /></span></div><strong>36</strong><small className="positive"><TrendingUp size={13} /> 8.2% <em>vs yesterday</em></small><div className="sparkline gold-line"><span /><span /><span /><span /><span /><span /><span /><span /></div></article>
                <article className="stat-card"><div className="stat-top"><span>Occupied tables</span><span className="stat-icon green"><Table2 size={19} /></span></div><strong>08 <small className="muted-total">/ 12</small></strong><small className="neutral">4 tables available</small><div className="progress-track"><span style={{ width: "66%" }} /></div></article>
                <article className="stat-card"><div className="stat-top"><span>Recorded expenses</span><span className="stat-icon blue"><Wallet size={19} /></span></div><strong>Rs. 8,750.00</strong><small className="neutral">Today’s recorded expenses</small><div className="progress-track blue-track"><span style={{ width: "28%" }} /></div></article>
              </div>

              <div className="content-grid">
                <section className="panel orders-panel">
                  <div className="panel-heading"><div><h2>Recent orders</h2><p>Latest activity from your restaurant</p></div><button className="text-button" onClick={() => setActive("Orders")}>View all <span>→</span></button></div>
                  <div className="table-tools"><div className="search-box"><Search size={15} /><input value={query} onChange={e => setQuery(e.target.value)} placeholder="Search orders..." /></div><button className="filter-button">Today <ChevronDown size={14} /></button></div>
                  <div className="orders-table"><div className="table-head"><span>ORDER</span><span>TYPE / TABLE</span><span>ITEMS</span><span>TOTAL</span><span>STATUS</span></div>
                    {recentOrders.filter(o => (o.id + o.table + o.items).toLowerCase().includes(query.toLowerCase())).map(order => <div className="order-row" key={order.id}><b>{order.id}<small>{order.time}</small></b><span>{order.type}<small>{order.table}</small></span><span className="item-summary">{order.items}</span><strong>{order.total}</strong><span><i className={"status " + order.status.toLowerCase()}>{order.status}</i></span></div>)}
                  </div>
                </section>
                <section className="panel quick-panel">
                  <div className="panel-heading"><div><h2>Quick actions</h2><p>Common tasks at a glance</p></div></div>
                  <div className="quick-actions">
                    <button onClick={() => setActive("Point of Sale")}><span className="quick-icon red"><ShoppingBag size={19} /></span><span><b>New order</b><small>Create a dine-in or takeaway order</small></span><span className="quick-arrow">→</span></button>
                    <button onClick={() => setActive("Tables")}><span className="quick-icon gold"><Table2 size={19} /></span><span><b>Manage tables</b><small>View table availability</small></span><span className="quick-arrow">→</span></button>
                    <button onClick={() => setActive("Products")}><span className="quick-icon green"><Coffee size={19} /></span><span><b>Manage products</b><small>Update menu and prices</small></span><span className="quick-arrow">→</span></button>
                    <button onClick={() => setActive("Expenses")}><span className="quick-icon blue"><CreditCard size={19} /></span><span><b>Add expense</b><small>Record a restaurant expense</small></span><span className="quick-arrow">→</span></button>
                  </div>
                </section>
              </div>

              <div className="bottom-grid">
                <section className="panel summary-panel"><div className="panel-heading"><div><h2>Today’s sales summary</h2><p>Sales split by order type</p></div><span className="period-tag">TODAY</span></div><div className="sales-summary"><div className="donut"><div><b>Rs. 48.2K</b><small>Total sales</small></div></div><div className="legend"><div><i className="legend-dot dine" /><span>Dine-in<small>24 orders</small></span><b>Rs. 34,600</b></div><div><i className="legend-dot take" /><span>Takeaway<small>12 orders</small></span><b>Rs. 13,650</b></div></div></div></section>
                <section className="panel status-panel"><div className="panel-heading"><div><h2>System status</h2><p>Local services and connectivity</p></div><span className="live-tag preview-tag">PREVIEW</span></div><div className="system-list"><div><span><Activity size={16} /> Application</span><b className="status-warning">Preview only</b></div><div><span><CircleDollarSign size={16} /> Local database</span><b className="status-warning">Not connected</b></div><div><span><ChefHat size={16} /> Kitchen printer</span><b className="status-warning">Not configured</b></div></div></section>
              </div>
            </>
          ) : active === "Staff & Usage" ? (
            <>
              <div className="preview-notice"><strong>Tracking foundation added</strong><span>These services are being connected to the Owner dashboard. No staff or installation information is sent to an external service by default.</span></div>
              <div className="content-grid">
                <section className="panel status-panel">
                  <div className="panel-heading"><div><h2>Staff accounts</h2><p>People who can access this restaurant's POS</p></div><span className="coming-tag">API READY</span></div>
                  <div className="system-list">
                    <div><span><Users size={16} /> Account totals and roles</span><b className="status-warning">API implemented</b></div>
                    <div><span><Activity size={16} /> Create, edit, disable and reactivate</span><b className="status-warning">API implemented</b></div>
                    <div><span><Clock3 size={16} /> Last login, password reset and audit history</span><b className="status-warning">API implemented</b></div>
                  </div>
                  <p className="module-note">The Owner-only API now supports staff creation, profile and role updates, disabling/reactivating accounts, temporary password resets and audit history. The interactive UI will connect after the secure login flow and protected token storage are implemented.</p>
                </section>
                <section className="panel status-panel">
                  <div className="panel-heading"><div><h2>Restaurant installations</h2><p>Count of restaurants using F DORA</p></div><span className="coming-tag">IN DEVELOPMENT</span></div>
                  <div className="system-list">
                    <div><span><Globe2 size={16} /> Anonymous installation ID</span><b className="status-warning">Created locally</b></div>
                    <div><span><ShieldCheck size={16} /> External sharing</span><b className="status-warning">Disabled</b></div>
                    <div><span><Activity size={16} /> Central registry</span><b className="status-warning">Not connected</b></div>
                  </div>
                  <p className="module-note">A central registry is needed to count installations across different restaurants. The local POS will keep working without internet, and registration will require the Owner's permission.</p>
                </section>
              </div>
            </>
          ) : (
            <section className="panel placeholder-panel"><div className="placeholder-icon"><ChefHat size={28} /></div><h2>{active} workspace</h2><p>This module is part of the implementation plan. Its screens and backend workflows will be added in the next development stages.</p><span className="coming-tag">MODULE IN DEVELOPMENT</span></section>
          )}
          <footer>© 2026 F DORA Restaurant POS <span>Designed for simple, reliable restaurant operations.</span></footer>
        </section>
      </main>
    </div>
  );
}

export default App;
