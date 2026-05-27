use std::sync::Arc;
use std::time::Duration;

use nanoid::nanoid;
use sea_orm::ActiveValue::Set;
use sea_orm::{ActiveModelTrait, DatabaseConnection, EntityTrait};
use teloxide::dispatching::UpdateHandler;
use teloxide::dispatching::dialogue::InMemStorage;
use teloxide::prelude::*;
use teloxide::types::{ButtonRequest, InlineKeyboardButton, InlineKeyboardMarkup, KeyboardButton, KeyboardMarkup, Me};
use tokio::time::sleep;

use crate::{DATABASE_ERROR_MESSAGE, handlers};
use crate::database::{users}; 
use crate::handlers::{GlobalState, HandlerError};
use super::{MyDialogue, HandlerResult};

#[derive(Clone, Default)]
pub enum RegistrationState {
    #[default]
    Start,
    ReceivePhoneNumber {
        pending_text: Option<String>,
    },
}

pub async fn check_auth(bot: Bot, msg: Message, dialogue: MyDialogue, db: DatabaseConnection) -> Option<users::Model> {
    let tg_id = msg.from.as_ref()?.id.0 as i64;

    match users::Entity::find_by_id(tg_id).one(&db).await {
        Ok(Some(user)) => {
            Some(user)
        }
        Ok(None) => {
            let keyboard = KeyboardMarkup::new(vec![
                vec![KeyboardButton::new("📱 Отправить номер телефона").request(ButtonRequest::Contact)],
            ])
                .resize_keyboard()
                .one_time_keyboard();

            let pending_text = msg.text().map(|t| t.to_string());

            let _ = 
                bot.send_message(
                    msg.chat.id,
                    "🔗 Для использования бота докажите, что вы не робот, отправив свой номер телефона"
                )
                .reply_markup(keyboard)
                .await;

            let _ = dialogue.update(GlobalState::Registration(RegistrationState::ReceivePhoneNumber{pending_text})).await;
            None
        }
        Err(err) => {
            log::error!("Database error: {:?}", err);
            let _ = bot.send_message(msg.chat.id, DATABASE_ERROR_MESSAGE).await;
            None
        }
    }
}

pub async fn check_auth_callback(
    bot: Bot,
    q: CallbackQuery,
    dialogue: MyDialogue,
    db: DatabaseConnection,
) -> Option<users::Model> {
    let tg_id = q.from.id.0 as i64;

    match users::Entity::find_by_id(tg_id).one(&db).await {
        Ok(Some(user)) => Some(user),

        Ok(None) => {
            let _ = bot.answer_callback_query(q.id.clone()).await;

            let keyboard = KeyboardMarkup::new(vec![vec![
                KeyboardButton::new("📱 Отправить номер телефона")
                    .request(ButtonRequest::Contact),
            ]])
            .resize_keyboard()
            .one_time_keyboard();

            let _ = bot
                .send_message(
                    q.message.as_ref()?.chat().id,
                    "🔗 Для использования бота докажите, что вы не робот, отправив свой номер телефона",
                )
                .reply_markup(keyboard)
                .await;

            let pending_text = q.regular_message()?.text().map(|t| t.to_string());

            let _ = dialogue
                .update(GlobalState::Registration(
                    RegistrationState::ReceivePhoneNumber{pending_text},
                ))
                .await;

            None
        }

        Err(err) => {
            log::error!("Database error: {:?}", err);
            let _ = bot
                .answer_callback_query(q.id)
                .text(DATABASE_ERROR_MESSAGE)
                .show_alert(true)
                .await;
            None
        }
    }
}

async fn receive_phone_number(bot: Bot, dialogue: MyDialogue, msg: Message, db: DatabaseConnection, state: GlobalState, me: Arc<Me>) -> HandlerResult {
    let pending_text = match &state {
        GlobalState::Registration(RegistrationState::ReceivePhoneNumber { pending_text }) => {
            pending_text.clone()
        }
        _ => None,
    };

    if let Some(contact) = msg.contact() {
        dialogue.exit().await?;
        
        let user = users::ActiveModel {
            id: Set(msg.from.as_ref().unwrap().id.0 as i64),
            message_id: Set(nanoid!(12)),
            number: Set(contact.phone_number.to_owned()),
            ..Default::default()
        };

        match user.insert(&db).await {
            Ok(inserted_user) => {
                let notif = bot.send_message(msg.chat.id, "✅ Вы успешно подтвердили свою личность! Одну секунду...").await?;

                sleep(Duration::from_millis(2_500)).await;
                let _ = bot.delete_messages(msg.chat.id, [msg.reply_to_message().unwrap().id, msg.id, notif.id]).await;

                if let Some(text) = pending_text {
                    if let Some(payload) = text.strip_prefix("/start ") {
                        let payload = payload.to_string();
                        handlers::forward::prepare(&bot, &dialogue, &msg, &db, &inserted_user, &payload).await;
                    } else if text == "/start" {
                        let link = format!("https://t.me/{}?start={}", me.username(), inserted_user.message_id);

                        let keyboard = InlineKeyboardMarkup::new(vec![
                            vec![InlineKeyboardButton::url("🌍 Переслать", format!("tg://msg_url?url={}", link).parse().unwrap())],
                            vec![InlineKeyboardButton::callback("📊 Статистика", "stats")]
                        ]);

                        bot.send_message(
                            msg.chat.id, 
                            format!("🔗 Вот твоя личная ссылка:\n{}\nОпубликуй её и получай анонимные сообщения", link)
                        ).reply_markup(keyboard).await?;
                    }
                }
            }
            Err(e) => {
                log::error!("Insert error: {:?}", e);
                bot.send_message(msg.chat.id, "Произошла ошибка на сервере.").await?;
            }
        }

    } else {
        let keyboard = KeyboardMarkup::new(vec![
            vec![KeyboardButton::new("📱 Отправить номер телефона").request(ButtonRequest::Contact)],
        ])
            .resize_keyboard()
            .one_time_keyboard();

        bot.send_message(msg.chat.id, "Отправьте контакт!").reply_markup(keyboard).await?;
    }

    Ok(())
}

pub fn schema() -> UpdateHandler<HandlerError> {
    dptree::entry()
        .branch(
            Update::filter_message()
            .enter_dialogue::<Message, InMemStorage<GlobalState>, GlobalState>()
            .filter(|state: GlobalState| {
                matches!(state, GlobalState::Registration(RegistrationState::ReceivePhoneNumber{..}))
            })
            .filter(|msg: Message| msg.contact().is_some())
            .endpoint(receive_phone_number)
        )
        
}