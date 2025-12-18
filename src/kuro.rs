use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;
use worker::*;

#[derive(Debug, Clone, Copy)]
pub enum GameType {
    Pgr,
    Wuwa,
}

impl GameType {
    pub const fn value(self) -> &'static str {
        match self {
            GameType::Pgr => "2",
            GameType::Wuwa => "3",
        }
    }

    pub const fn name_zh(self) -> &'static str {
        match self {
            GameType::Pgr => "战双",
            GameType::Wuwa => "鸣潮",
        }
    }

    pub const fn server_id(self) -> &'static str {
        match self {
            GameType::Pgr => "1000",
            GameType::Wuwa => "76402e5b20be2c39f095a152090afddc",
        }
    }
}

pub mod api {
    pub const USER_MINE: &str = "https://api.kurobbs.com/user/mineV2";
    pub const USER_SIGN_IN: &str = "https://api.kurobbs.com/user/signIn";
    pub const USER_ROLE_LIST: &str = "https://api.kurobbs.com/user/role/findRoleList";

    pub const FORUM_LIST: &str = "https://api.kurobbs.com/forum/list";
    pub const FORUM_POST_DETAIL: &str = "https://api.kurobbs.com/forum/getPostDetail";
    pub const FORUM_LIKE: &str = "https://api.kurobbs.com/forum/like";

    pub const TASK_PROCESS: &str = "https://api.kurobbs.com/encourage/level/getTaskProcess";
    pub const TASK_SHARE: &str = "https://api.kurobbs.com/encourage/level/shareTask";

    pub const GOLD_TOTAL: &str = "https://api.kurobbs.com/encourage/gold/getTotalGold";

    pub const GAME_SIGN_IN: &str = "https://api.kurobbs.com/encourage/signIn/v2";
    pub const GAME_SIGN_RECORD: &str = "https://api.kurobbs.com/encourage/signIn/queryRecordV2";
    pub const GAME_SIGN_INIT: &str = "https://api.kurobbs.com/encourage/signIn/initSignInV2";
    pub const GAME_REPLENISH_SIGN: &str = "https://api.kurobbs.com/encourage/signIn/repleSigInV2";
}

#[derive(Debug, Clone)]
pub struct KuroIds {
    pub devcode: String,
    pub distinct_id: String,
}

impl KuroIds {
    pub fn new() -> Self {
        Self {
            devcode: Uuid::new_v4().to_string(),
            distinct_id: Uuid::new_v4().to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiResponse {
    pub code: i32,
    #[serde(default, rename = "msg")]
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
}

impl ApiResponse {
    pub fn is_success(&self) -> bool {
        self.code == 200
    }
}

#[derive(Debug, Clone)]
pub struct KuroClient {
    env: Env,
    token: String,
    ids: KuroIds,
}

impl KuroClient {
    pub fn new(env: Env, token: String, ids: KuroIds) -> Self {
        Self { env, token, ids }
    }

    fn bbs_headers(&self) -> Result<Headers> {
        let mut h = Headers::new();
        h.set("Accept", "*/*")?;
        h.set("Accept-Language", "zh-CN,zh-Hans;q=0.9")?;
        h.set("Accept-Encoding", "gzip, deflate, br")?;
        h.set("Connection", "keep-alive")?;

        h.set("Host", "api.kurobbs.com")?;
        h.set("source", "ios")?;
        h.set("lang", "zh-Hans")?;
        h.set("User-Agent", "KuroGameBox/48 CFNetwork/1492.0.1 Darwin/23.3.0")?;
        h.set("channelId", "1")?;
        h.set("channel", "appstore")?;
        h.set("version", "2.2.0")?;
        h.set("model", "iPhone15,2")?;
        h.set("osVersion", "17.3")?;
        h.set("Content-Type", "application/x-www-form-urlencoded; charset=utf-8")?;

        h.set("Cookie", &format!("user_token={}", self.token))?;
        h.set("Ip", "127.0.0.1")?;
        h.set("distinct_id", &self.ids.distinct_id)?;
        h.set("devCode", &self.ids.devcode)?;
        h.set("token", &self.token)?;
        Ok(h)
    }

    fn game_headers(&self) -> Result<Headers> {
        let mut h = Headers::new();
        h.set("Accept", "application/json, text/plain, */*")?;
        h.set("Accept-Language", "zh-CN,zh-Hans;q=0.9")?;
        h.set("Accept-Encoding", "gzip, deflate, br")?;
        h.set("Connection", "keep-alive")?;

        h.set("Host", "api.kurobbs.com")?;
        h.set("Sec-Fetch-Site", "same-site")?;
        h.set("source", "ios")?;
        h.set("Sec-Fetch-Mode", "cors")?;
        h.set("Origin", "https://web-static.kurobbs.com")?;
        h.set(
            "User-Agent",
            "Mozilla/5.0 (iPhone; CPU iPhone OS 17_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) KuroGameBox/2.2.0",
        )?;

        let dev = "127.0.0.1, Mozilla/5.0 (iPhone; CPU iPhone OS 17_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) KuroGameBox/2.2.0";
        h.set("devCode", dev)?;
        h.set("token", &self.token)?;
        Ok(h)
    }

    fn user_info_headers(&self) -> Result<Headers> {
        let mut h = Headers::new();
        h.set("osversion", "Android")?;
        h.set("countrycode", "CN")?;
        h.set("ip", "10.0.2.233")?;
        h.set("model", "2211133C")?;
        h.set("source", "android")?;
        h.set("lang", "zh-Hans")?;
        h.set("version", "1.0.9")?;
        h.set("versioncode", "1090")?;
        h.set("content-type", "application/x-www-form-urlencoded")?;
        h.set("accept-encoding", "gzip")?;
        h.set("user-agent", "okhttp/3.10.0")?;

        h.set("devcode", &self.ids.devcode)?;
        h.set("distinct_id", &self.ids.distinct_id)?;
        h.set("token", &self.token)?;
        Ok(h)
    }

    async fn post_form(&self, url: &str, headers: Headers, data: Option<HashMap<String, String>>) -> Result<ApiResponse> {
        let mut init = RequestInit::new();
        init.with_method(Method::Post);

        let body = if let Some(map) = data {
            let mut parts: Vec<String> = Vec::new();
            for (k, v) in map {
                parts.push(format!("{}={}", urlencoding::encode(&k), urlencoding::encode(&v)));
            }
            parts.join("&")
        } else {
            "".to_string()
        };

        init.with_headers(headers);
        init.with_body(Some(body.into()));

        let req = Request::new_with_init(url, &init)?;
        let mut resp = Fetch::Request(req).send().await?;

        let status = resp.status_code();
        let text = resp.text().await?;

        if status < 200 || status >= 300 {
            return Err(Error::RustError(format!("HTTP {status}; body={text}")));
        }

        let v: ApiResponse = serde_json::from_str(&text)
            .map_err(|e| Error::RustError(format!("解析 JSON 失败: {e}; body={text}")))?;
        Ok(v)
    }

    pub async fn bbs_post(&self, url: &str, data: Option<HashMap<String, String>>) -> Result<ApiResponse> {
        let h = self.bbs_headers()?;
        self.post_form(url, h, data).await
    }

    pub async fn game_post(&self, url: &str, data: Option<HashMap<String, String>>) -> Result<ApiResponse> {
        let h = self.game_headers()?;
        self.post_form(url, h, data).await
    }

    pub async fn user_info_post(&self, url: &str, data: Option<HashMap<String, String>>) -> Result<ApiResponse> {
        let h = self.user_info_headers()?;
        self.post_form(url, h, data).await
    }

    pub fn env(&self) -> &Env {
        &self.env
    }
}
