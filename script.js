const COLUMNS = "id, title, location, asset, priority, status, owner, description";
const STATUSES = ["待派工", "處理中", "已完成"];

const assets = [
  { name: "冰水主機 CH-01", status: "正常", owner: "空調組", next: "2026-04-29" },
  { name: "核心交換器 SW-CORE-2", status: "注意", owner: "網管組", next: "2026-04-27" },
  { name: "柴油發電機 DG-05", status: "正常", owner: "機電組", next: "2026-05-02" },
  { name: "監視主機 NVR-07", status: "維修中", owner: "弱電組", next: "2026-04-25" }
];

const schedule = [
  { time: "09:30", task: "A 棟 3F 冷氣檢修", engineer: "王建宏", level: "緊急" },
  { time: "11:00", task: "B 棟入口監視器排障", engineer: "陳雅婷", level: "高" },
  { time: "14:30", task: "機房 UPS 月檢", engineer: "林志遠", level: "一般" }
];

const ticketTable = document.querySelector("#ticket-table");
const assetList = document.querySelector("#asset-list");
const scheduleList = document.querySelector("#schedule-list");
const activeCount = document.querySelector("#active-count");
const doneCount = document.querySelector("#done-count");
const priorityCount = document.querySelector("#priority-count");
const healthRate = document.querySelector("#health-rate");
const ticketForm = document.querySelector("#ticket-form");

let tickets = [];
let sb; // Supabase 用戶端

// 工單內容可能由其他人輸入,顯示前一律跳脫
const esc = (value) => String(value ?? "").replace(/[&<>"']/g, (c) => ({
  "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
}[c]));

// 資料庫的 id 是整數,畫面顯示成 MT-xxxx
const toTicket = (row) => ({ ...row, id: `MT-${row.id}` });

const loadTickets = async () => {
  const { data, error } = await sb.from("mt_tickets").select(COLUMNS).order("id", { ascending: false });
  if (error) throw new Error(`讀取工單失敗:${error.message}`);
  return data.map(toTicket);
};

const showLoadError = (message) => {
  ticketTable.innerHTML = `<tr><td colspan="7">${esc(message)}</td></tr>`;
};

const statusClass = (status) => {
  if (status === "已完成") return "status-done";
  if (status === "處理中") return "status-progress";
  return "status-open";
};

const priorityClass = (priority) => {
  if (priority === "緊急") return "priority-urgent";
  if (priority === "高") return "priority-high";
  return "priority-normal";
};

const renderTickets = () => {
  ticketTable.innerHTML = tickets.map((ticket) => `
    <tr>
      <td>${esc(ticket.id)}</td>
      <td>
        <strong>${esc(ticket.title)}</strong>
        <div class="asset-meta">${esc(ticket.description)}</div>
      </td>
      <td>${esc(ticket.location)}</td>
      <td>${esc(ticket.asset)}</td>
      <td><span class="priority-pill ${priorityClass(ticket.priority)}">${esc(ticket.priority)}</span></td>
      <td>
        <select class="status-pill status-select ${statusClass(ticket.status)}"
                data-ticket-id="${esc(ticket.id)}" aria-label="工單 ${esc(ticket.id)} 狀態">
          ${STATUSES.map((s) => `<option value="${s}"${s === ticket.status ? " selected" : ""}>${s}</option>`).join("")}
        </select>
      </td>
      <td>${esc(ticket.owner) || "未指派"}</td>
    </tr>
  `).join("");
};

const renderAssets = () => {
  assetList.innerHTML = assets.map((asset) => `
    <article class="asset-item">
      <h4>${asset.name}</h4>
      <p class="asset-meta">負責單位：${asset.owner}</p>
      <div class="asset-tags">
        <span class="tag">狀態：${asset.status}</span>
        <span class="tag">下次保養：${asset.next}</span>
      </div>
    </article>
  `).join("");
};

const renderSchedule = () => {
  scheduleList.innerHTML = schedule.map((item) => `
    <article class="schedule-item">
      <h4>${item.time} ${item.task}</h4>
      <p class="schedule-meta">技師：${item.engineer}</p>
      <div class="schedule-tags">
        <span class="tag">優先：${item.level}</span>
      </div>
    </article>
  `).join("");
};

const updateStats = () => {
  const active = tickets.filter((ticket) => ticket.status !== "已完成").length;
  const done = tickets.filter((ticket) => ticket.status === "已完成").length;
  const priority = tickets.filter((ticket) => ticket.priority === "高" || ticket.priority === "緊急").length;
  const healthy = Math.round((assets.filter((asset) => asset.status === "正常").length / assets.length) * 100);

  activeCount.textContent = active;
  doneCount.textContent = done;
  priorityCount.textContent = priority;
  healthRate.textContent = `${healthy}%`;
};

ticketForm.addEventListener("submit", async (event) => {
  event.preventDefault();

  const payload = {
    title: document.querySelector("#ticket-title").value.trim(),
    location: document.querySelector("#ticket-location").value.trim(),
    asset: document.querySelector("#ticket-asset").value,
    priority: document.querySelector("#ticket-priority").value,
    owner: document.querySelector("#ticket-owner").value.trim(),
    description: document.querySelector("#ticket-description").value.trim()
  };

  const submitButton = ticketForm.querySelector("[type=submit]");
  submitButton.disabled = true;

  try {
    if (!payload.title || !payload.location) throw new Error("主旨與地點為必填");
    if (!payload.description) delete payload.description; // 使用資料庫預設文字
    const { data, error } = await sb.from("mt_tickets").insert(payload).select(COLUMNS).single();
    if (error) throw new Error(`送出失敗:${error.message}`);
    tickets.unshift(toTicket(data));
    renderTickets();
    updateStats();
    ticketForm.reset();
  } catch (error) {
    alert(error.message);
  } finally {
    submitButton.disabled = false;
  }
});

// 更改工單狀態:事件委派,表格重繪後仍有效
ticketTable.addEventListener("change", async (event) => {
  const select = event.target.closest(".status-select");
  if (!select) return;

  const ticket = tickets.find((t) => t.id === select.dataset.ticketId);
  if (!ticket) return;

  select.disabled = true;
  const { data, error } = await sb
    .from("mt_tickets")
    .update({ status: select.value })
    .eq("id", Number(ticket.id.slice(3)))
    .select(COLUMNS)
    .single();
  if (error) alert(`更新失敗:${error.message}`);
  else Object.assign(ticket, toTicket(data));
  // 成功就顯示新狀態,失敗則還原成原本的狀態
  renderTickets();
  updateStats();
});

document.querySelectorAll("[data-open-ticket]").forEach((button) => {
  button.addEventListener("click", () => {
    document.querySelector("#ticket-title").focus();
    document.querySelector("#tickets").scrollIntoView({ behavior: "smooth", block: "start" });
  });
});

document.querySelector("[data-scroll-assets]").addEventListener("click", () => {
  document.querySelector("#assets").scrollIntoView({ behavior: "smooth", block: "start" });
});

renderAssets();
renderSchedule();
updateStats();

const loginForm = document.querySelector("#login-form");
const loginError = document.querySelector("#login-error");
const loginButton = loginForm.querySelector("[type=submit]");
let currentUserId = null;

const showSession = async (session) => {
  if (session) {
    // 名單外的帳號讀不到任何資料,這裡只是給出清楚的訊息並登出
    const { data: allowed, error } = await sb.rpc("mt_is_allowed");
    if (error || !allowed) {
      loginError.textContent = error ? `無法確認權限:${error.message}` : "這個帳號沒有使用權限";
      await sb.auth.signOut({ scope: "local" });
      return;
    }
  }
  document.querySelector("#login-screen").hidden = Boolean(session);
  document.querySelector("#app-shell").hidden = !session;
  document.querySelector("#user-email").textContent = session?.user.email ?? "";

  const userId = session?.user.id ?? null;
  if (userId === currentUserId) return; // 更新權杖時不必重新載入
  currentUserId = userId;
  tickets = [];
  renderTickets();
  updateStats();
  if (!session) return;

  loadTickets()
    .then((data) => {
      tickets = data;
      renderTickets();
      updateStats();
    })
    .catch((error) => showLoadError(error.message));
};

loginForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  loginError.textContent = "";
  loginButton.disabled = true;
  const { error } = await sb.auth.signInWithPassword({
    email: document.querySelector("#login-email").value.trim(),
    password: document.querySelector("#login-password").value
  });
  if (error) loginError.textContent = `登入失敗:${error.message}`;
  else loginForm.reset();
  loginButton.disabled = false;
});

document.querySelector("#logout-button").addEventListener("click", () => {
  sb.auth.signOut({ scope: "local" });
});

const initAuth = async () => {
  if (!window.supabase) throw new Error("無法載入 Supabase 程式庫,請檢查網路");
  const config = window.APP_CONFIG;
  if (!config?.supabaseUrl || !config?.supabaseKey) throw new Error("尚未設定 config.js 的 Supabase 金鑰");
  sb = window.supabase.createClient(config.supabaseUrl, config.supabaseKey);
  // callback 內不可直接呼叫其他 auth 方法,延後一輪執行
  sb.auth.onAuthStateChange((_event, session) => setTimeout(() => showSession(session), 0));
  loginButton.disabled = false;
};

initAuth().catch((error) => { loginError.textContent = error.message; });
