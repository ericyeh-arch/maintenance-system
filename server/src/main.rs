use std::sync::Arc;

use axum::{
    extract::{Path, Request, State},
    http::{header, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{get, patch},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{sqlite::SqlitePoolOptions, FromRow, SqlitePool};
use tower_http::services::ServeFile;

const ASSET_TYPES: [&str; 5] = ["空調", "監視系統", "網路設備", "電力系統", "辦公設備"];
const PRIORITIES: [&str; 3] = ["一般", "高", "緊急"];
const STATUSES: [&str; 3] = ["待派工", "處理中", "已完成"];

#[derive(Serialize, FromRow)]
struct Ticket {
    id: String,
    title: String,
    location: String,
    asset: String,
    priority: String,
    status: String,
    owner: String,
    description: String,
}

#[derive(Deserialize)]
struct NewTicket {
    title: String,
    location: String,
    asset: String,
    priority: String,
    #[serde(default)]
    owner: String,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct StatusUpdate {
    status: String,
}

type ApiError = (StatusCode, Json<Value>);

fn bad_request(msg: &str) -> ApiError {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": msg })))
}

fn db_err(e: sqlx::Error) -> ApiError {
    eprintln!("資料庫錯誤:{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "伺服器錯誤" })))
}

// id 在資料庫是整數,對外顯示成 MT-xxxx
const SELECT_COLS: &str = "'MT-' || id AS id, title, location, asset, priority, status, owner, description";

struct Auth {
    http: reqwest::Client,
    url: String,
    publishable_key: String,
    allowed_emails: Vec<String>,
}

impl Auth {
    fn from_env() -> Self {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| panic!("請設定環境變數 {name}(見 README.md)"))
        };
        Auth {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .expect("無法建立 HTTP 用戶端"),
            url: var("SUPABASE_URL").trim_end_matches('/').to_string(),
            // 只能放 publishable / anon 金鑰,這個值會傳給瀏覽器
            publishable_key: var("SUPABASE_PUBLISHABLE_KEY"),
            allowed_emails: var("ALLOWED_EMAILS")
                .split(',')
                .map(|e| e.trim().to_lowercase())
                .filter(|e| !e.is_empty())
                .collect(),
        }
    }
}

#[derive(Deserialize)]
struct SupabaseUser {
    email: Option<String>,
}

// 保護工單 API:向 Supabase 確認權杖有效,再比對允許名單
async fn require_user(
    State(auth): State<Arc<Auth>>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let fail = |code: StatusCode, msg: &str| (code, Json(json!({ "error": msg })));
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "請先登入"))?;

    let res = auth
        .http
        .get(format!("{}/auth/v1/user", auth.url))
        .header("apikey", &auth.publishable_key)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| {
            eprintln!("無法連線到 Supabase:{e}");
            fail(StatusCode::BAD_GATEWAY, "無法連線到驗證服務")
        })?;

    if res.status().is_server_error() {
        return Err(fail(StatusCode::BAD_GATEWAY, "驗證服務暫時異常"));
    }
    if !res.status().is_success() {
        return Err(fail(StatusCode::UNAUTHORIZED, "登入已失效,請重新登入"));
    }

    let user: SupabaseUser = res.json().await.map_err(|e| {
        eprintln!("Supabase 回應格式錯誤:{e}");
        fail(StatusCode::BAD_GATEWAY, "驗證服務回應異常")
    })?;
    let email = user.email.unwrap_or_default().to_lowercase();
    if !auth.allowed_emails.contains(&email) {
        return Err(fail(StatusCode::FORBIDDEN, "這個帳號沒有使用權限"));
    }

    Ok(next.run(req).await)
}

async fn list_tickets(State(db): State<SqlitePool>) -> Result<Json<Vec<Ticket>>, ApiError> {
    sqlx::query_as::<_, Ticket>(&format!("SELECT {SELECT_COLS} FROM tickets ORDER BY id DESC"))
        .fetch_all(&db)
        .await
        .map(Json)
        .map_err(db_err)
}

async fn create_ticket(
    State(db): State<SqlitePool>,
    Json(body): Json<NewTicket>,
) -> Result<(StatusCode, Json<Ticket>), ApiError> {
    let title = body.title.trim();
    let location = body.location.trim();
    if title.is_empty() || location.is_empty() {
        return Err(bad_request("主旨與地點為必填"));
    }
    if !ASSET_TYPES.contains(&body.asset.as_str()) {
        return Err(bad_request("設備類型不正確"));
    }
    if !PRIORITIES.contains(&body.priority.as_str()) {
        return Err(bad_request("優先等級不正確"));
    }
    let description = match body.description.trim() {
        "" => "尚未補充問題描述。",
        d => d,
    };

    sqlx::query_as::<_, Ticket>(&format!(
        "INSERT INTO tickets (title, location, asset, priority, status, owner, description)
         VALUES (?, ?, ?, ?, '待派工', ?, ?)
         RETURNING {SELECT_COLS}"
    ))
    .bind(title)
    .bind(location)
    .bind(&body.asset)
    .bind(&body.priority)
    .bind(body.owner.trim())
    .bind(description)
    .fetch_one(&db)
    .await
    .map(|t| (StatusCode::CREATED, Json(t)))
    .map_err(db_err)
}

async fn update_status(
    State(db): State<SqlitePool>,
    Path(code): Path<String>,
    Json(body): Json<StatusUpdate>,
) -> Result<Json<Ticket>, ApiError> {
    // 路徑用對外編號(MT-2401),轉回資料庫的整數 id
    let id: i64 = code
        .strip_prefix("MT-")
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| bad_request("工單編號格式不正確"))?;
    if !STATUSES.contains(&body.status.as_str()) {
        return Err(bad_request("狀態不正確"));
    }

    sqlx::query_as::<_, Ticket>(&format!(
        "UPDATE tickets SET status = ? WHERE id = ? RETURNING {SELECT_COLS}"
    ))
    .bind(&body.status)
    .bind(id)
    .fetch_optional(&db)
    .await
    .map_err(db_err)?
    .map(Json)
    .ok_or((StatusCode::NOT_FOUND, Json(json!({ "error": "找不到這張工單" }))))
}

async fn init_db(db: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS tickets (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            title       TEXT NOT NULL,
            location    TEXT NOT NULL,
            asset       TEXT NOT NULL,
            priority    TEXT NOT NULL,
            status      TEXT NOT NULL DEFAULT '待派工',
            owner       TEXT NOT NULL DEFAULT '',
            description TEXT NOT NULL DEFAULT ''
        )",
    )
    .execute(db)
    .await?;

    // 空資料表時放入原本前端的三筆範例工單,編號延續 MT-2401 ~ 2403
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM tickets").fetch_one(db).await?;
    if count == 0 {
        let seeds = [
            (2401, "三樓冷氣無法啟動", "A 棟 3F", "空調", "緊急", "處理中", "王建宏", "主機無法送風，影響會議室使用。"),
            (2402, "入口監視器影像中斷", "B 棟 1F", "監視系統", "高", "待派工", "陳雅婷", "凌晨開始無影像，需確認供電與網路。"),
            (2403, "辦公區印表機卡紙", "總部 6F", "辦公設備", "一般", "已完成", "林志遠", "已清除紙張並完成測試列印。"),
        ];
        for s in seeds {
            sqlx::query(
                "INSERT INTO tickets (id, title, location, asset, priority, status, owner, description)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(s.0).bind(s.1).bind(s.2).bind(s.3).bind(s.4).bind(s.5).bind(s.6).bind(s.7)
            .execute(db)
            .await?;
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let auth = Arc::new(Auth::from_env());
    let public_config = json!({
        "supabaseUrl": auth.url,
        "supabaseKey": auth.publishable_key,
    });

    let db = SqlitePoolOptions::new()
        .max_connections(5)
        .connect("sqlite://maintenance.db?mode=rwc")
        .await
        .expect("無法開啟資料庫");
    init_db(&db).await.expect("初始化資料庫失敗");

    // 只開放三個前端檔案,不會暴露 server/ 內的原始碼與資料庫。
    // 前端目錄預設為上一層(從 server/ 執行時),可用 FRONTEND_DIR 覆寫。
    let dir = std::env::var("FRONTEND_DIR").unwrap_or_else(|_| "..".to_string());
    let api = Router::new()
        .route("/api/tickets", get(list_tickets).post(create_ticket))
        .route("/api/tickets/{code}", patch(update_status))
        .route_layer(middleware::from_fn_with_state(auth, require_user))
        .with_state(db);
    let app = Router::new()
        .route("/api/config", get(move || async move { Json(public_config) }))
        .merge(api)
        .route_service("/", ServeFile::new(format!("{dir}/index.html")))
        .route_service("/index.html", ServeFile::new(format!("{dir}/index.html")))
        .route_service("/styles.css", ServeFile::new(format!("{dir}/styles.css")))
        .route_service("/script.js", ServeFile::new(format!("{dir}/script.js")));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3200").await.unwrap();
    println!("維修系統啟動:http://127.0.0.1:3200");
    axum::serve(listener, app).await.unwrap();
}
