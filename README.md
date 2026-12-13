# 維修工單系統

純 HTML/CSS/JS,部署在 GitHub Pages;登入與工單資料使用 Supabase。

網址:https://ericyeh-arch.github.io/maintenance-system/

## Supabase 設定

1. SQL Editor:整份執行 `supabase/schema.sql`。
2. Authentication → Sign In / Providers:啟用 Email,**關閉「Allow new users to sign up」**。
3. Authentication → Users → Add user:建立帳號(勾選自動確認)。
4. SQL Editor:把帳號加入名單(Email 用小寫)。不要把真實 Email 寫進這個公開儲存庫。
   ```sql
   insert into public.mt_allowed_emails (email) values ('you@example.com');
   ```
5. Project Settings → API Keys:把 publishable key 填進 `config.js`。
   **不要使用 secret / service_role key。**

停用帳號:`delete from public.mt_allowed_emails where email = 'you@example.com';`

## 本機預覽

```powershell
python -m http.server 3200 --bind 127.0.0.1
```
