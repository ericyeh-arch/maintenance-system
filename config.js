// 這兩個值本來就會送到瀏覽器,可以公開;資料由 supabase/schema.sql 的權限規則保護。
// 絕對不要填 secret 或 service_role 金鑰。
window.APP_CONFIG = {
  supabaseUrl: "https://yhdqsqnbjqznrjcpoeei.supabase.co",
  supabaseKey: "" // 貼上 publishable key (sb_publishable_...)
};
