use std::sync::Arc;

use teloxide::{dispatching::dialogue::InMemStorage, prelude::*};
use sea_orm::{Database, DatabaseConnection};

mod database;
mod handlers;

pub const DATABASE_ERROR_MESSAGE: &str = "Произошла ошибка на сервере. Пожалуйста, попробуйте позже.";

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    pretty_env_logger::init();

    log::info!("Starting bot...");

    let db: DatabaseConnection = Database::connect(std::env::var("DATABASE_URL").expect("env DATABASE_URL not set"))
        .await
        .expect("Cannot connect to db");

    let bot = Bot::from_env();
    let me = Arc::new(bot.get_me().await.unwrap());

    Dispatcher::builder(bot, handlers::schema())
        .dependencies(dptree::deps![me, InMemStorage::<handlers::GlobalState>::new(), db])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;
}