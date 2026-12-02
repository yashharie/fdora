import { useState } from "react";
import {
  Activity, Bell, ChefHat, ChevronDown, CircleDollarSign, ClipboardList,
  Clock3, Coffee, CreditCard, LayoutDashboard, Package,
  Plus, Search, Settings, ShoppingBag, Table2, TrendingUp, Wallet, Users, Globe2, ShieldCheck
} from "lucide-react";

type Section = "Dashboard" | "Point of Sale" | "Tables" | "Orders" | "Products" | "Expenses" | "Reports" | "Staff & Usage" | "Settings";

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
          <button className="profile"><div className="avatar">AD</div><div><b>Administrator</b><small>Owner account</small></div><ChevronDown size={16} /></button>
        </div>
      </aside>

      <main className="main-area">
        <header className="topbar">
          <div className="breadcrumb"><span>F DORA</span><b>/</b>{active}</div>
          <div className="top-actions">
            <div className="date-chip"><Clock3 size={15} /> {new Date().toLocaleDateString("en-LK", { weekday: "long", day: "2-digit", month: "long", year: "numeric" })}</div>
            <button className="icon-button" aria-label="Notifications"><Bell size={18} /><i /></button>
            <div className="top-avatar">AD</div>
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
