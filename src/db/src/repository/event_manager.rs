//! `event_table`: the scheduled game events.

use hyunasf_protocol::generated::tables::Event;
use sqlx::MySqlPool;

use super::columns::signed;

#[derive(Clone)]
pub struct EventRepository {
    pool: MySqlPool,
}

impl EventRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Every event row. Times are unix seconds (an unset `0000-00-00` time reads as 0); the status and the time
    /// texts are filled in by the calendar.
    pub async fn load_events(&self) -> Result<Vec<Event>, sqlx::Error> {
        let statement = "SELECT CAST(id AS SIGNED), CAST(eventIndex+0 AS SIGNED), CAST(COALESCE(UNIX_TIMESTAMP(startTime), 0) AS SIGNED), CAST(COALESCE(UNIX_TIMESTAMP(endTime), 0) AS SIGNED), \
             CAST(empireFlag AS SIGNED), CAST(channelFlag AS SIGNED), CAST(value0 AS SIGNED), CAST(value1 AS SIGNED), CAST(value2 AS SIGNED), CAST(value3 AS SIGNED) FROM event_table";
        let rows = sqlx::query(statement).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                let mut event = Event {
                    id: signed(row, 0)? as u32,
                    event_idx: signed(row, 1)? as u8,
                    start_time: signed(row, 2)? as i32,
                    end_time: signed(row, 3)? as i32,
                    empire: signed(row, 4)? as u8,
                    channel: signed(row, 5)? as u8,
                    ..Event::default()
                };
                for (slot, value) in event.value.iter_mut().enumerate() {
                    *value = signed(row, 6 + slot)? as u32;
                }
                Ok(event)
            })
            .collect()
    }

    /// Stores that an event ended now.
    pub async fn end_now(&self, id: u32) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE event_table SET endTime = NOW() WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }
}
