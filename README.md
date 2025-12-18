# Kuro-AutoSignin（Cloudflare Workers 入口 / Rust）

本目录提供 Cloudflare Workers 的入口实现：

- HTTP 触发：`GET /run`
- 定时触发：Cron Trigger（见 wrangler.toml 的 `[triggers]`）

## 配置

### KURO_USERS

使用环境变量/secret 传入多账号 JSON：

```json
[
  {"name": "u1", "token": "...", "auto_reple_sign": true},
  {"name": "u2", "token": "...", "auto_reple_sign": false}
]
```

建议用 secret：

```bash
wrangler secret put KURO_USERS
```

### PUSH_WEBHOOK_URL（可选）

如果设置了 `PUSH_WEBHOOK_URL`，Worker 会把本次运行的文本结果以 JSON POST 的方式发过去：

```json
{"title":"库街区签到","message":"..."}
```

## 本地开发与部署（示例）

1. 安装 wrangler（Node.js 环境）：

```bash
npm i -g wrangler
```

2. 在本目录执行：

```bash
wrangler dev
```

3. 部署：

```bash
wrangler deploy
```

> 说明：Rust Workers 需要 wasm 构建环境；本项目使用 `worker-build`。若你希望用官方模板初始化，也可以 `wrangler init --from-template cloudflare/workers-rs` 后再拷贝逻辑。
