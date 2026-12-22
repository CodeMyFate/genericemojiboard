#[derive(Debug, sqlx::FromRow)]
pub struct StarboardMessage {
    pub message_id: i64,
    pub starboard_id: i32,
    pub starboard_message_id: Option<i64>,
    pub last_known_point_count: i16,
}

impl StarboardMessage {
    pub async fn create(
        pool: &sqlx::PgPool,
        message_id: i64,
        starboard_message_id: Option<i64>,
        starboard_id: i32,
        last_known_point_count: i32,
    ) -> sqlx::Result<Option<Self>> {
        let point_count = last_known_point_count as i16;
        sqlx::query_as!(
            Self,
            "INSERT INTO starboard_messages
            (message_id, starboard_id, starboard_message_id, last_known_point_count)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT DO NOTHING RETURNING *",
            message_id,
            starboard_id,
            starboard_message_id,
            point_count,
        )
        .fetch_optional(pool)
        .await
    }

    pub async fn delete(
        pool: &sqlx::PgPool,
        starboard_message_id: i64,
    ) -> sqlx::Result<Option<Self>> {
        sqlx::query_as!(
            Self,
            "DELETE FROM starboard_messages WHERE starboard_message_id=$1
            RETURNING *",
            starboard_message_id,
        )
        .fetch_optional(pool)
        .await
    }

    pub async fn get(pool: &sqlx::PgPool, starboard_message_id: i64) -> sqlx::Result<Option<Self>> {
        sqlx::query_as!(
            Self,
            "SELECT * FROM starboard_messages WHERE starboard_message_id=$1",
            starboard_message_id,
        )
        .fetch_optional(pool)
        .await
    }

    pub async fn get_by_starboard(
        pool: &sqlx::PgPool,
        message_id: i64,
        starboard_id: i32,
    ) -> sqlx::Result<Option<Self>> {
        sqlx::query_as!(
            Self,
            "SELECT * FROM starboard_messages WHERE starboard_id=$1 AND message_id=$2",
            starboard_id,
            message_id,
        )
        .fetch_optional(pool)
        .await
    }

    pub async fn remove(&self, pool: &sqlx::PgPool) -> sqlx::Result<()> {
        sqlx::query!(
            "DELETE FROM starboard_messages WHERE message_id=$1 AND starboard_id=$2",
            self.message_id,
            self.starboard_id,
        )
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn set_last_point_count(
        &self,
        pool: &sqlx::PgPool,
        point_count: i16,
    ) -> sqlx::Result<()> {
        sqlx::query!(
            "UPDATE starboard_messages SET last_known_point_count=$1
             WHERE message_id=$2 AND starboard_id=$3",
            point_count,
            self.message_id,
            self.starboard_id,
        )
        .execute(pool)
        .await?;
        Ok(())
    }
}

#[sqlx::test]
#[ignore = "needs a PostgreSQL DATABASE_URL with permission to create test databases"]
async fn web_entries_update_and_remove_independently(pool: sqlx::PgPool) -> sqlx::Result<()> {
    use crate::database::{DbGuild, DbMessage, DbUser, Starboard};

    DbGuild::create(&pool, 1).await?;
    DbUser::create(&pool, 2, false).await?;
    let board = Starboard::create(&pool, &"test".to_owned(), 3, 1, None)
        .await?
        .unwrap();
    for id in [4, 5] {
        DbMessage::create(&pool, id, 1, 3, 2, false).await?;
        StarboardMessage::create(&pool, id, None, board.id, 1).await?;
    }
    let get = |id| StarboardMessage::get_by_starboard(&pool, id, board.id);
    let first = get(4).await?.unwrap();
    assert!(first.starboard_message_id.is_none());
    first.set_last_point_count(&pool, 7).await?;
    assert_eq!(get(4).await?.unwrap().last_known_point_count, 7);
    first.remove(&pool).await?;
    assert!(get(4).await?.is_none());
    assert_eq!(get(5).await?.unwrap().last_known_point_count, 1);
    Ok(())
}
