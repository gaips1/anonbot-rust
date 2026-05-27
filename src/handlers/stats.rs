use teloxide::dispatching::UpdateHandler;
use teloxide::dispatching::dialogue::{GetChatId, InMemStorage};
use teloxide::prelude::*;
use teloxide::types::ParseMode;

use crate::database::users;
use crate::handlers;

fn get_stats_text(getted_messages: i32, sended_messages: i32) -> String {
    format!(
        "<b>📊 Статистика твоей ссылки\n\n💬 Получено сообщений: {}\n📨 Отправлено сообщений: {}</b>\n\n😉 Распространяй ссылку и получай больше анонимных сообщений.",
        getted_messages, sended_messages
    )
}

async fn handle_stats(
    bot: Bot,
    msg: Message,
    user: users::Model
) -> handlers::HandlerResult {
    bot.send_message(msg.chat.id, get_stats_text(user.getted_messages, user.sended_messages)).parse_mode(ParseMode::Html).await?;
    Ok(())
}

async fn handle_callback_stats(
    bot: Bot,
    q: CallbackQuery,
    user: users::Model
) -> handlers::HandlerResult {
    bot.answer_callback_query(q.id.clone()).await?;
    bot.send_message(q.chat_id().unwrap(), get_stats_text(user.getted_messages, user.sended_messages)).parse_mode(ParseMode::Html).await?;
    Ok(())
}

pub fn schema() -> UpdateHandler<handlers::HandlerError> {
    dptree::entry()
        .branch(
        Update::filter_message()
            .branch(
                Message::filter_text()
                .filter(|text: String| text == "/stats")
                .enter_dialogue::<Message, InMemStorage<handlers::GlobalState>, handlers::GlobalState>()
                .filter_map_async(handlers::auth::check_auth)     
                .endpoint(handle_stats)
            )
        )
        .branch(
            Update::filter_callback_query()
            .filter_map(|q: CallbackQuery| q.data)
            .branch(
                dptree::filter(|data: String| data == "stats")
                .enter_dialogue::<CallbackQuery, InMemStorage<handlers::GlobalState>, handlers::GlobalState>()
                .filter_map_async(handlers::auth::check_auth_callback)
                .endpoint(handle_callback_stats),
            )
        )
}