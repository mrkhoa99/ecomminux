//! A job that runs every hour and handles the new day of each channel (spec 091). Needs PostgreSQL, see `DATABASE_URL`.

#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

mod support;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::TimeZone;
use ecomminux_kernel::command::{Command, CommandError, Tx};
use schedule::api::{NewDay, new_days};
use sqlx::postgres::PgPool;
use support::{Ask, Report, Shop, TEST, shop};

const LINE: i64 = 1;
const PAGO: i64 = 2;

/// Between these two, it is always another day.
fn channels() -> Vec<(i64, TimeZone)> {
    let zone = |name: &str| TimeZone::find(name).unwrap();
    vec![
        (LINE, zone("Pacific/Kiritimati")),
        (PAGO, zone("Pacific/Pago_Pago")),
    ]
}

/// Writes one line for the day of a channel.
struct Work<'a> {
    day: &'a NewDay,
    fails: bool,
}

impl Command for Work<'_> {
    const NAME: &'static str = "office.work";
    const ACCESS: Access = Access::Public;
    type Output = bool;

    async fn run(&self, tx: &mut Tx) -> Result<bool, CommandError> {
        tx.nothing_to_record();
        if !self.day.done(tx).await? {
            return Ok(false);
        }
        let sql = "INSERT INTO public.work VALUES ($1, $2)";
        let work = sqlx::query(sql).bind(self.day.channel).bind(&self.day.day);
        work.execute(tx.db()).await?;
        match self.fails {
            true => Err(CommandError::internal("the work has failed")),
            false => Ok(true),
        }
    }
}

async fn days(shop: &Shop) -> Vec<NewDay> {
    new_days::<Report>(&shop.database, &channels())
        .await
        .unwrap()
}

async fn ready(db: &PgPool) -> Shop {
    let shop = shop(db).await;
    shop.sql("CREATE TABLE public.work (channel bigint, day text)")
        .await;
    // A new channel begins with its next day.
    assert_eq!(days(&shop).await, []);
    shop
}

async fn back(shop: &Shop, channel: i64, days: u32) {
    let sql =
        format!("UPDATE schedule.local_day SET day = day - {days} WHERE channel_id = {channel}");
    shop.sql(&sql).await;
}

#[sqlx::test(migrations = false)]
async fn each_channel_has_its_own_day(db: PgPool) {
    let shop = ready(&db).await;
    let saved = "SELECT string_agg(to_char(day, 'YYYY-MM-DD'), ' ' ORDER BY channel_id) FROM schedule.local_day";
    let real = "SELECT to_char(now() AT TIME ZONE 'Pacific/Kiritimati', 'YYYY-MM-DD ')
         || to_char(now() AT TIME ZONE 'Pacific/Pago_Pago', 'YYYY-MM-DD')";
    let today = shop.text(saved).await;
    assert_eq!(today, shop.text(real).await);
    let (line, pago) = today.split_once(' ').unwrap();
    assert!(line > pago);

    back(&shop, PAGO, 1).await;
    let found = days(&shop).await;
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].channel, &*found[0].day), (PAGO, pago));
    // Another job has its own days.
    let other = new_days::<Ask>(&shop.database, &channels()).await;
    assert_eq!(other.unwrap(), []);

    let work = Work {
        day: &found[0],
        fails: false,
    };
    assert!(shop.database.execute(&TEST, &work).await.unwrap());
    assert_eq!(days(&shop).await, []);
    // The same day again, for example from a worker that was slower.
    assert!(!shop.database.execute(&TEST, &work).await.unwrap());
    assert_eq!(shop.text("SELECT count(*) FROM public.work").await, "1");
}

#[sqlx::test(migrations = false)]
async fn a_day_that_failed_comes_again(db: PgPool) {
    let shop = ready(&db).await;
    for channel in [LINE, PAGO] {
        back(&shop, channel, 3).await;
    }
    let found = days(&shop).await;
    assert_eq!(found.len(), 2);
    for (day, fails) in found.iter().zip([true, false]) {
        let done = shop.database.execute(&TEST, &Work { day, fails }).await;
        assert_eq!(done.is_err(), fails);
    }
    // One channel does not stop the other, and nothing is half done.
    let again = days(&shop).await;
    assert_eq!(again, found[..1]);
    assert_eq!(
        shop.text("SELECT string_agg(channel::text, ' ') FROM public.work")
            .await,
        "2"
    );
    // Three days were missed. They come as one, and the job can see it.
    let missed = format!("SELECT date '{}' - date '{}'", again[0].day, again[0].last);
    assert_eq!(shop.text(&missed).await, "3");
}

#[sqlx::test(migrations = false)]
async fn two_workers_at_the_same_moment(db: PgPool) {
    let shop = ready(&db).await;
    back(&shop, LINE, 1).await;
    let found = days(&shop).await;
    let work = Work {
        day: &found[0],
        fails: false,
    };
    let one = async || shop.database.execute(&TEST, &work).await;
    let (a, b, c, d) = tokio::join!(one(), one(), one(), one());
    let done = [a, b, c, d]
        .into_iter()
        .filter(|done| *done.as_ref().unwrap());
    assert_eq!(done.count(), 1);
    assert_eq!(shop.text("SELECT count(*) FROM public.work").await, "1");
}

/// It gets a time zone where it is still yesterday.
#[sqlx::test(migrations = false)]
async fn a_channel_moves_to_the_west(db: PgPool) {
    let shop = ready(&db).await;
    let mut channels = channels();
    channels[0].1 = channels[1].1.clone();
    let found = new_days::<Report>(&shop.database, &channels);
    assert_eq!(found.await.unwrap(), []);
}
