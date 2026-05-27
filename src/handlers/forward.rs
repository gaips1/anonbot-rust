use sea_orm::sea_query::Expr;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use teloxide::dispatching::dialogue::{GetChatId, InMemStorage};
use teloxide::dispatching::{UpdateHandler};
use teloxide::prelude::*;
use teloxide::sugar::request::RequestReplyExt;
use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup, MessageId};

use crate::DATABASE_ERROR_MESSAGE;
use crate::database::{users}; 
use crate::handlers::{GlobalState, HandlerError, auth, forward};
use super::{MyDialogue, HandlerResult};

#[derive(Clone, Default)]
pub enum ForwardState {
    #[default]
    Start,
    #[allow(dead_code)]
    ReceiveText { forward_to_user: users::Model },
}

pub async fn prepare(
    bot: &Bot,
    dialogue: &MyDialogue,
    msg: &Message,
    db: &DatabaseConnection,
    user: &users::Model,
    message_id: &str
) {
    match users::Entity::find().filter(users::Column::MessageId.eq(message_id)).one(db).await {
        Ok(Some(forward_to_user)) => {
            if !cfg!(debug_assertions) {
                if forward_to_user.id == user.id {
                    let _ = bot.send_message(msg.chat.id, "Вы не можете отправить сообщение самому себе").await;
                    return
                }
            }

            let keyboard = InlineKeyboardMarkup::new(vec![
                vec![InlineKeyboardButton::callback("❌ Отмена", "cancel_forward")],
            ]);

            let _ = bot.send_message(
                msg.chat.id,
                "🚀 Здесь можно отправить анонимное сообщение человеку, который опубликовал эту ссылку.\n\nНапишите сюда всё, что хотите ему передать, и через несколько секунд он получит ваше сообщение, но не будет знать от кого.\n\nОтправить можно фото, видео, 💬 текст, 🔊 голосовые, 📷видеосообщения (кружки), гифки, а также стикеры.\n\n⚠️ Это полностью анонимно!",
            ).reply_markup(keyboard).await;

            let _ = dialogue.update(GlobalState::Forward(ForwardState::ReceiveText { forward_to_user })).await;

            return
        }

        Ok(None) => {
            let _ = bot.send_message(msg.chat.id, "Пользователь не найден").await;
            return
        }

        Err(err) => {
            log::error!("Database error: {:?}", err);
            let _ = bot.send_message(msg.chat.id, DATABASE_ERROR_MESSAGE).await;
            return
        }
    }
}

async fn receive_text(
    bot: Bot,
    dialogue: MyDialogue,
    msg: Message,
    db: DatabaseConnection,
    user: users::Model,
    state: GlobalState
) -> HandlerResult {
    let forward_to_user = match state {
        GlobalState::Forward(ForwardState::ReceiveText { forward_to_user }) => forward_to_user,
        _ => return Ok(()),
    };

    dialogue.exit().await?;
    
    let forward_to_user_chat_id = ChatId(forward_to_user.id);

    let Ok(forwarded_message_id) = bot.copy_message(forward_to_user_chat_id, msg.chat.id, msg.id).await else {
        bot.send_message(msg.chat.id, "Не удалось отправить ваше сообщение пользователю").await?;
        return Ok(())
    };

    let keyboard = InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback("🔁 Ответить", format!("forward/{}", user.message_id))],
    ]);

    let notification_text = if !forward_to_user.is_admin {
        "📨 Получено новое сообщение".to_string()
    } else {
        format!(
            "📨 Получено новое сообщение\n\nИмя: {} Айди: {}  Юзернейм: {}  Номер: {}",
            msg.from.as_ref().unwrap().full_name(),
            msg.from.as_ref().unwrap().id.0,
            msg.from.as_ref().unwrap().username.as_deref().unwrap_or("недоступно"),
            forward_to_user.number
        )
    };

    let Ok(_) = bot.send_message(forward_to_user_chat_id, notification_text).reply_to(forwarded_message_id).reply_markup(keyboard).await else {
        bot.send_message(msg.chat.id, "Не удалось отправить ваше сообщение пользователю").await?;
        return Ok(())
    };

    let keyboard = InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback("🔁 Отправить ещё", format!("forward/{}", forward_to_user.message_id))],
    ]);

    let _ = bot.send_message(msg.chat.id, "✅ Сообщение успешно отправлено!").reply_markup(keyboard).await;
    let _ = bot.delete_messages(msg.chat.id, [msg.id, MessageId(msg.id.0-1)]).await;

    let sended_expr = Expr::case(
        Expr::col(users::Column::Id).eq(user.id),
        Expr::col(users::Column::SendedMessages).add(1)
    )
    .finally(Expr::col(users::Column::SendedMessages))
    .into();

    let getted_expr = Expr::case(
        Expr::col(users::Column::Id).eq(forward_to_user.id),
        Expr::col(users::Column::GettedMessages).add(1)
    )
    .finally(Expr::col(users::Column::GettedMessages))
    .into();

    users::Entity::update_many()
        .col_expr(users::Column::SendedMessages, sended_expr)
        .col_expr(users::Column::GettedMessages, getted_expr)
        .filter(users::Column::Id.is_in(vec![user.id, forward_to_user.id]))
        .exec(&db)
        .await?;

    Ok(())
}

async fn cancel_forward_handler(
    bot: Bot,
    dialogue: MyDialogue,
    q: CallbackQuery,
) -> HandlerResult {
    dialogue.exit().await?;
    if let Some(msg) = q.message {
        bot.delete_message(msg.chat().id, msg.id()).await?;
    }
    bot.answer_callback_query(q.id).await?;
    Ok(())
}

async fn forward_callback_handler(
    bot: Bot,
    dialogue: MyDialogue,
    q: CallbackQuery,
    user: users::Model,
    db: DatabaseConnection,
) -> HandlerResult {
    let Some((_, message_id)) = q.data.as_deref().unwrap().split_once('/') else {
        return Ok(());
    };

    bot.answer_callback_query(q.id.clone()).await?;
    
    if !cfg!(debug_assertions) {
        if message_id == user.message_id {
            bot.send_message(q.chat_id().unwrap(), "Вы не можете отправить сообщение самому себе").await?;
            return Ok(());
        }
    }
    
    forward::prepare(&bot, &dialogue, q.regular_message().unwrap(), &db, &user, message_id).await;

    Ok(())
}

pub fn schema() -> UpdateHandler<HandlerError> {
    dptree::entry()
        .branch(
            Update::filter_message()
            .enter_dialogue::<Message, InMemStorage<GlobalState>, GlobalState>()
            .filter(|state: GlobalState| {
                matches!(state, GlobalState::Forward(ForwardState::ReceiveText { forward_to_user: _ }))
            })
            .filter_map_async(auth::check_auth)
            .endpoint(receive_text)
        )
        .branch(
            Update::filter_callback_query()
            .filter_map(|q: CallbackQuery| q.data)
            .branch(
                dptree::filter(|data: String| data.starts_with("forward/"))
                .enter_dialogue::<CallbackQuery, InMemStorage<GlobalState>, GlobalState>()
                .filter_map_async(auth::check_auth_callback)
                .endpoint(forward_callback_handler),
            )
            .enter_dialogue::<CallbackQuery, InMemStorage<GlobalState>, GlobalState>()
            .filter(|state: GlobalState| {
                matches!(state, GlobalState::Forward(ForwardState::ReceiveText { forward_to_user: _ }))
            })
            .branch(
                dptree::filter(|data: String| data == "cancel_forward")
                .filter_map_async(auth::check_auth_callback)
                .endpoint(cancel_forward_handler),
            )
        )
}