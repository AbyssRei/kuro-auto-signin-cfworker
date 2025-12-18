use worker::*;

mod kuro;
mod signin;

#[event(fetch)]
pub async fn fetch(req: Request, env: Env, ctx: Context) -> Result<Response> {
    console_error_panic_hook::set_once();

    let url = req.url()?;
    match url.path() {
        "/" => Response::ok("ok"),
        "/run" => {
            ctx.wait_until(async move {
                let _ = signin::run_all(&env).await;
            });
            Response::ok("triggered")
        }
        _ => Response::error("Not Found", 404),
    }
}

#[event(scheduled)]
pub async fn scheduled(_event: ScheduledEvent, env: Env, _ctx: ScheduleContext) -> Result<()> {
    console_error_panic_hook::set_once();
    let _ = signin::run_all(&env).await;
    Ok(())
}
