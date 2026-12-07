use std::{env, ffi::OsString, net::Ipv4Addr};

use switchyard::{app, coach::Coach};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database =
        env::var_os("SWITCHYARD_DB").unwrap_or_else(|| OsString::from("switchyard.sqlite3"));
    let port: u16 = env::var("SWITCHYARD_PORT")
        .unwrap_or_else(|_| "3000".into())
        .parse()?;
    let router = app(database, Coach::from_env())?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    println!("Switchyard is running at http://{}", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}
