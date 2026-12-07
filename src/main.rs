use std::{
    env,
    ffi::OsString,
    fs,
    net::{IpAddr, Ipv4Addr},
    str::FromStr,
};

use axum::{Json, routing::get};
use serde_json::json;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use switchyard::{app, browser_origin, coach::Coach, hosted_app};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = env::var("SWITCHYARD_PORT")
        .unwrap_or_else(|_| "3000".into())
        .parse()?;
    let coach = Coach::from_env();
    let local_path = env::var_os("SWITCHYARD_DB");
    let mode = match env::var("SWITCHYARD_MODE") {
        Ok(mode) => mode,
        Err(env::VarError::NotPresent)
            if local_path.is_some() && env::var_os("DATABASE_URL").is_none() =>
        {
            "local".into()
        }
        Err(env::VarError::NotPresent) => "hosted".into(),
        Err(env::VarError::NotUnicode(_)) => return Err("Invalid SWITCHYARD_MODE.".into()),
    };
    let (router, bind) = match mode.as_str() {
        "local" => {
            let path = local_path.unwrap_or_else(|| OsString::from("switchyard.sqlite3"));
            let url = match env::var("SWITCHYARD_ACCOUNT_ORIGIN") {
                Ok(value) => Some(browser_origin(&value)?.to_string()),
                Err(env::VarError::NotPresent) => None,
                Err(env::VarError::NotUnicode(_)) => {
                    return Err("Invalid SWITCHYARD_ACCOUNT_ORIGIN.".into());
                }
            };
            let router = app(path, coach)?.route(
                "/api/account-site",
                get(move || {
                    let response = Json(json!({ "url": url }));
                    async move { response }
                }),
            );
            (router, IpAddr::V4(Ipv4Addr::LOCALHOST))
        }
        "hosted" => {
            let database_url = env::var("DATABASE_URL").map_err(|error| match error {
                env::VarError::NotPresent => "Set DATABASE_URL to start hosted Switchyard, or set SWITCHYARD_MODE=local for SQLite.",
                env::VarError::NotUnicode(_) => "Invalid DATABASE_URL.",
            })?;
            let origin = env::var("SWITCHYARD_ORIGIN")
                .map_err(|_| "Set SWITCHYARD_ORIGIN to the public browser origin.")?;
            let bind = env::var("SWITCHYARD_BIND")
                .ok()
                .map_or(Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)), |value| value.parse())?;
            let mut options =
                PgConnectOptions::from_str(&database_url).map_err(|_| "Invalid DATABASE_URL.")?;
            if let Some(path) = env::var_os("SWITCHYARD_DATABASE_PASSWORD_FILE") {
                let password = fs::read_to_string(path)
                    .map_err(|_| "Could not read SWITCHYARD_DATABASE_PASSWORD_FILE.")?;
                let password = password.trim();
                if password.is_empty() {
                    return Err("SWITCHYARD_DATABASE_PASSWORD_FILE is empty.".into());
                }
                options = options.password(password);
            }
            let pool = PgPoolOptions::new().max_connections(10).connect_with(options).await
                .map_err(|_| "Could not connect to PostgreSQL. Check the database configuration and availability.")?;
            (hosted_app(pool, coach, origin).await?, bind)
        }
        _ => return Err("SWITCHYARD_MODE must be hosted or local.".into()),
    };
    let listener = TcpListener::bind((bind, port)).await?;
    println!("Switchyard is running at http://{}", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}
