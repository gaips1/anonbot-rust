use std::sync::Arc;

use sea_orm::DatabaseConnection;
use teloxide::dispatching::UpdateHandler;
use teloxide::dispatching::dialogue::InMemStorage;
use teloxide::prelude::*;
use teloxide::types::InlineKeyboardButton;
use teloxide::types::InlineKeyboardMarkup;
use teloxide::types::Me;
use teloxide::utils::command::BotCommands;

use crate::database::users;
use crate::handlers;

#[derive(BotCommands, Clone)]
#[command(rename_rule = "lowercase")]
pub enum StartCommand {
    #[command()]
    Start(String),
}

async fn handle_start(
    bot: Bot,
    dialogue: handlers::MyDialogue,
    msg: Message,
    db: DatabaseConnection,
    user: users::Model,
    cmd: StartCommand,
    me: Arc<Me>
) -> handlers::HandlerResult {
    match cmd {
        StartCommand::Start(payload) => {
            if payload.is_empty() {
                let link = format!("https://t.me/{}?start={}", me.username(), user.message_id);

                let keyboard = InlineKeyboardMarkup::new(vec![
                    vec![InlineKeyboardButton::url("🌍 Переслать", format!("tg://msg_url?url={}", link).parse().unwrap())],
                    vec![InlineKeyboardButton::callback("📊 Статистика", "stats")]
                ]);

                bot.send_message(
                    msg.chat.id, 
                    format!("🔗 Вот твоя личная ссылка:\n{}\nОпубликуй её и получай анонимные сообщения", link)
                ).reply_markup(keyboard).await?;

            } else {
                if !cfg!(debug_assertions) {
                    if payload == user.message_id {
                        bot.send_message(msg.chat.id, "Вы не можете отправить сообщение самому себе").await?;
                        return Ok(());
                    }
                }

                handlers::forward::prepare(&bot, &dialogue, &msg, &db, &user, &payload).await;
            }
        }
    }
    Ok(())
}

pub fn schema() -> UpdateHandler<handlers::HandlerError> {
    dptree::entry()
        .branch(
        Update::filter_message()
            .filter_command::<StartCommand>()
            .enter_dialogue::<Message, InMemStorage<handlers::GlobalState>, handlers::GlobalState>() 
            .filter_map_async(handlers::auth::check_auth)     
            .endpoint(handle_start),
        )
}