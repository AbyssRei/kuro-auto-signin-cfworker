use crate::kuro::{api, GameType, KuroClient, KuroIds};
use chrono::Local;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use worker::*;

#[derive(Debug, Clone, Deserialize)]
struct UserItem {
    name: String,
    token: String,
    #[serde(default)]
    auto_reple_sign: bool,
}

pub async fn run_all(env: &Env) -> Result<()> {
    let users = load_users(env)?;
    if users.is_empty() {
        console_log!("KURO_USERS 为空，跳过执行");
        return Ok(());
    }

    let mut all_messages: Vec<String> = Vec::new();
    let current_date = Local::now().format("%Y-%m-%d").to_string();
    all_messages.push(format!("{current_date} 开始签到任务"));

    for u in users {
        let msgs = run_user(env.clone(), &u).await;
        match msgs {
            Ok(mut m) => all_messages.append(&mut m),
            Err(e) => all_messages.push(format!("{} 签到失败: {e}", u.name)),
        }
    }

    // 汇总推送（可选）
    if let Ok(url) = env.var("PUSH_WEBHOOK_URL") {
        let url = url.to_string();
        if !url.trim().is_empty() {
            let msg = all_messages.join("\n");
            let _ = post_webhook(&url, "库街区签到", &msg).await;
        }
    }

    Ok(())
}

fn load_users(env: &Env) -> Result<Vec<UserItem>> {
    let raw = env.var("KURO_USERS")?.to_string();
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(vec![]);
    }
    let users: Vec<UserItem> = serde_json::from_str(raw)
        .map_err(|e| Error::RustError(format!("解析 KURO_USERS 失败: {e}")))?;
    Ok(users)
}

async fn run_user(env: Env, user: &UserItem) -> Result<Vec<String>> {
    let mut messages = Vec::new();
    messages.push(format!("{} 签到开始", user.name));

    let ids = KuroIds::new();
    let client = KuroClient::new(env, user.token.clone(), ids);

    // userId
    let user_id = get_user_id(&client).await?.unwrap_or_default();

    // roleId
    let wuwa_role = get_game_role_id(&client, 3).await?;
    let pgr_role = get_game_role_id(&client, 2).await?;

    let month = Local::now().format("%m").to_string();

    if let Some(role_id) = wuwa_role {
        let r = game_sign_in(&client, GameType::Wuwa, &role_id, &user_id, &month, user.auto_reple_sign).await?;
        messages.push(r);
    }

    if let Some(role_id) = pgr_role {
        let r = game_sign_in(&client, GameType::Pgr, &role_id, &user_id, &month, user.auto_reple_sign).await?;
        messages.push(r);
    }

    let forum_msg = forum_tasks(&client).await?;
    messages.push(forum_msg);

    messages.push(format!("{} 签到结束", user.name));
    Ok(messages)
}

async fn get_user_id(client: &KuroClient) -> Result<Option<String>> {
    let resp = client.user_info_post(api::USER_MINE, None).await?;
    if resp.is_success() {
        if let Some(data) = resp.data {
            return Ok(data
                .get("mine")
                .and_then(|m| m.get("userId"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()));
        }
    }
    Ok(None)
}

async fn get_game_role_id(client: &KuroClient, game_id: i32) -> Result<Option<String>> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), game_id.to_string());

    let resp = client.user_info_post(api::USER_ROLE_LIST, Some(data)).await?;
    if resp.is_success() {
        if let Some(Value::Array(arr)) = resp.data {
            if let Some(first) = arr.first() {
                return Ok(first
                    .get("roleId")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()));
            }
        }
    }
    Ok(None)
}

async fn game_sign_in(
    client: &KuroClient,
    game_type: GameType,
    role_id: &str,
    user_id: &str,
    month: &str,
    auto_reple: bool,
) -> Result<String> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), game_type.value().to_string());
    data.insert("serverId".to_string(), game_type.server_id().to_string());
    data.insert("roleId".to_string(), role_id.to_string());
    data.insert("userId".to_string(), user_id.to_string());
    data.insert("reqMonth".to_string(), month.to_string());

    let resp = client.game_post(api::GAME_SIGN_IN, Some(data)).await?;

    let mut msg = if resp.code == 200 {
        format!("{} 签到成功", game_type.name_zh())
    } else if resp.code == 1511 {
        format!("{} 今天已签到", game_type.name_zh())
    } else if resp.code == 1513 {
        format!("{} 签到报错：用户信息异常", game_type.name_zh())
    } else if resp.code == 220 {
        format!("{} 签到报错：登录已过期，请重新登录", game_type.name_zh())
    } else {
        format!("{} 签到失败: {} (代码: {})", game_type.name_zh(), resp.message, resp.code)
    };

    // 奖励
    if resp.code == 200 || resp.code == 1511 {
        if let Some(reward) = get_sign_reward(client, game_type, role_id, user_id).await? {
            msg.push_str(&format!("，签到奖励: {reward}"));
        }
    }

    // 自动补签
    if auto_reple && (resp.code == 200 || resp.code == 1511) {
        let omission = check_replenish_count(client, game_type, role_id, user_id).await?;
        if omission > 0 {
            let rep = replenish_sign(client, game_type, role_id, user_id, month).await?;
            msg.push('\n');
            msg.push_str(&rep);
        }
    }

    Ok(msg)
}

async fn get_sign_reward(client: &KuroClient, game_type: GameType, role_id: &str, user_id: &str) -> Result<Option<String>> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), game_type.value().to_string());
    data.insert("serverId".to_string(), game_type.server_id().to_string());
    data.insert("roleId".to_string(), role_id.to_string());
    data.insert("userId".to_string(), user_id.to_string());

    let resp = client.game_post(api::GAME_SIGN_RECORD, Some(data)).await?;
    if resp.is_success() {
        if let Some(Value::Array(arr)) = resp.data {
            if let Some(first) = arr.first() {
                return Ok(first
                    .get("goodsName")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()));
            }
        }
    }
    Ok(None)
}

async fn check_replenish_count(client: &KuroClient, game_type: GameType, role_id: &str, user_id: &str) -> Result<i64> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), game_type.value().to_string());
    data.insert("serverId".to_string(), game_type.server_id().to_string());
    data.insert("roleId".to_string(), role_id.to_string());
    data.insert("userId".to_string(), user_id.to_string());

    let resp = client.game_post(api::GAME_SIGN_INIT, Some(data)).await?;
    if resp.is_success() {
        if let Some(data) = resp.data {
            return Ok(data.get("omissionNum").and_then(|v| v.as_i64()).unwrap_or(0));
        }
    }
    Ok(0)
}

async fn replenish_sign(client: &KuroClient, game_type: GameType, role_id: &str, user_id: &str, month: &str) -> Result<String> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), game_type.value().to_string());
    data.insert("serverId".to_string(), game_type.server_id().to_string());
    data.insert("roleId".to_string(), role_id.to_string());
    data.insert("userId".to_string(), user_id.to_string());
    data.insert("reqMonth".to_string(), month.to_string());

    let resp = client.game_post(api::GAME_REPLENISH_SIGN, Some(data)).await?;
    if resp.code == 200 {
        let mut msg = format!("{} 补签成功", game_type.name_zh());
        if let Some(reward) = get_sign_reward(client, game_type, role_id, user_id).await? {
            msg.push_str(&format!("，补签奖励: {reward}"));
        }
        Ok(msg)
    } else {
        Ok(format!("{} 补签失败: {}", game_type.name_zh(), resp.message))
    }
}

async fn forum_tasks(client: &KuroClient) -> Result<String> {
    let mut messages = Vec::new();

    let tasks = get_task_list(client).await?;
    let Some(tasks) = tasks else {
        return Ok("获取任务列表失败".to_string());
    };

    for task in tasks.iter() {
        if task.get("process").and_then(|v| v.as_i64()).unwrap_or(0) == 1 {
            continue;
        }
        let remark = task.get("remark").and_then(|v| v.as_str()).unwrap_or("");
        if remark.is_empty() {
            continue;
        }

        let task_result = match remark {
            "用户签到" => do_task_sign_in(client).await?,
            "浏览3篇帖子" => do_task_view_posts(client).await?,
            "点赞5次" => do_task_like_posts(client).await?,
            "分享1次帖子" => do_task_share_post(client).await?,
            _ => "".to_string(),
        };

        if !task_result.is_empty() {
            messages.push(format!("{remark}: {task_result}"));
        }
    }

    if let Some(tasks2) = get_task_list(client).await? {
        let gain_gold: i64 = tasks2
            .iter()
            .filter(|t| t.get("process").and_then(|v| v.as_i64()) == Some(1))
            .map(|t| t.get("gainGold").and_then(|v| v.as_i64()).unwrap_or(0))
            .sum();

        let total = get_total_gold(client).await?;
        let mut summary = format!("今日任务已完成，总计获取金币: {gain_gold}");
        if let Some(t) = total {
            summary.push_str(&format!("；现在剩余：{t} 金币"));
        }
        messages.push(summary);
    }

    Ok(messages.join("\n"))
}

async fn get_task_list(client: &KuroClient) -> Result<Option<Vec<Value>>> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), "0".to_string());

    let resp = client.bbs_post(api::TASK_PROCESS, Some(data)).await?;
    if resp.is_success() {
        if let Some(data) = resp.data {
            let tasks = data
                .get("dailyTask")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            return Ok(Some(tasks));
        }
    }
    Ok(None)
}

async fn get_total_gold(client: &KuroClient) -> Result<Option<i64>> {
    let resp = client.bbs_post(api::GOLD_TOTAL, None).await?;
    if resp.is_success() {
        if let Some(data) = resp.data {
            return Ok(Some(data.get("goldNum").and_then(|v| v.as_i64()).unwrap_or(0)));
        }
    }
    Ok(None)
}

async fn do_task_sign_in(client: &KuroClient) -> Result<String> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), "2".to_string());
    let resp = client.bbs_post(api::USER_SIGN_IN, Some(data)).await?;
    Ok(if resp.is_success() { "签到成功" } else { "签到失败" }.to_string())
}

async fn do_task_view_posts(client: &KuroClient) -> Result<String> {
    let Some(posts) = get_forum_list(client).await? else {
        return Ok("获取帖子列表失败".to_string());
    };
    let mut count = 0;
    for post in posts.iter().take(3) {
        if let Some(pid) = post.get("postId").and_then(|v| v.as_str()) {
            if get_post_detail(client, pid).await? {
                count += 1;
            }
        }
    }
    Ok(format!("已浏览 {count}/3 篇帖子"))
}

async fn do_task_like_posts(client: &KuroClient) -> Result<String> {
    let Some(posts) = get_forum_list(client).await? else {
        return Ok("获取帖子列表失败".to_string());
    };
    let mut count = 0;
    for post in posts.iter().take(5) {
        let Some(pid) = post.get("postId").and_then(|v| v.as_str()) else { continue; };
        let Some(uid) = post.get("userId").and_then(|v| v.as_str()) else { continue; };
        if like_post(client, pid, uid).await? {
            count += 1;
        }
    }
    Ok(format!("已点赞 {count}/5 次"))
}

async fn do_task_share_post(client: &KuroClient) -> Result<String> {
    let mut data = HashMap::new();
    data.insert("gameId".to_string(), "3".to_string());
    let resp = client.bbs_post(api::TASK_SHARE, Some(data)).await?;
    Ok(if resp.is_success() { "分享成功" } else { "分享失败" }.to_string())
}

async fn get_forum_list(client: &KuroClient) -> Result<Option<Vec<Value>>> {
    let mut data = HashMap::new();
    data.insert("forumId".to_string(), "9".to_string());
    data.insert("gameId".to_string(), "3".to_string());
    data.insert("pageIndex".to_string(), "1".to_string());
    data.insert("pageSize".to_string(), "20".to_string());
    data.insert("searchType".to_string(), "3".to_string());
    data.insert("timeType".to_string(), "0".to_string());

    let resp = client.bbs_post(api::FORUM_LIST, Some(data)).await?;
    if resp.is_success() {
        if let Some(data) = resp.data {
            let posts = data
                .get("postList")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            return Ok(Some(posts));
        }
    }
    Ok(None)
}

async fn get_post_detail(client: &KuroClient, post_id: &str) -> Result<bool> {
    let mut data = HashMap::new();
    data.insert("isOnlyPublisher".to_string(), "0".to_string());
    data.insert("postId".to_string(), post_id.to_string());
    data.insert("showOrderTyper".to_string(), "2".to_string());

    let resp = client.bbs_post(api::FORUM_POST_DETAIL, Some(data)).await?;
    Ok(resp.is_success())
}

async fn like_post(client: &KuroClient, post_id: &str, user_id: &str) -> Result<bool> {
    let mut data = HashMap::new();
    data.insert("forumId".to_string(), "11".to_string());
    data.insert("gameId".to_string(), "3".to_string());
    data.insert("likeType".to_string(), "1".to_string());
    data.insert("operateType".to_string(), "1".to_string());
    data.insert("postCommentId".to_string(), "".to_string());
    data.insert("postCommentReplyId".to_string(), "".to_string());
    data.insert("postId".to_string(), post_id.to_string());
    data.insert("postType".to_string(), "1".to_string());
    data.insert("toUserId".to_string(), user_id.to_string());

    let resp = client.bbs_post(api::FORUM_LIKE, Some(data)).await?;
    Ok(resp.is_success())
}

async fn post_webhook(url: &str, title: &str, message: &str) -> Result<()> {
    let payload = serde_json::json!({"title": title, "message": message});

    let mut init = RequestInit::new();
    init.with_method(Method::Post);
    let mut h = Headers::new();
    h.set("Content-Type", "application/json; charset=utf-8")?;
    init.with_headers(h);
    init.with_body(Some(payload.to_string().into()));

    let req = Request::new_with_init(url, &init)?;
    let _ = Fetch::Request(req).send().await?;
    Ok(())
}
