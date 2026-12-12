# 維修工單系統

HTML/CSS/JS 前端 + Rust (axum) 後端,工單存在本機 SQLite,登入使用 Supabase Auth。

## Supabase 設定

1. Authentication → Sign In / Providers:啟用 Email,關閉「Allow new users to sign up」。
2. Authentication → Users → Add user:建立帳號(勾選自動確認)。
3. 到 Project Settings → API Keys 複製 publishable key(或 anon key)。
   **不要使用 secret / service_role key。**

## 啟動 (PowerShell)

```powershell
cd server
$env:SUPABASE_URL = "https://<專案代碼>.supabase.co"
$env:SUPABASE_PUBLISHABLE_KEY = "<publishable key>"
$env:ALLOWED_EMAILS = "you@example.com,other@example.com"
cargo run
```

開啟 http://127.0.0.1:3200

`ALLOWED_EMAILS` 是可使用系統的帳號名單,新增使用者時要一併加入並重啟伺服器。
