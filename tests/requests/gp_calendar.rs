use super::*;
use chrono::{Months, Utc};
use med_tracker::models::_entities::{accounts, households};
use sea_orm::{ActiveModelTrait, Set};

#[tokio::test]
async fn gp_download_defaults_to_the_household_care_day() -> Result<(), Box<dyn std::error::Error>>
{
    let (fixture, boot) = boot_request_fixture().await;
    let household_zone = chrono_tz::Pacific::Kiritimati;
    let mut household: households::ActiveModel = fixture.household.clone().into();
    household.timezone = Set(household_zone.name().to_owned());
    household.update(&fixture.admin).await?;

    let mut account: accounts::ActiveModel = fixture.account.clone().into();
    let mut preferences = fixture.account.preferences.clone();
    preferences["time_zone"] = json!("Etc/GMT+12");
    account.preferences = Set(preferences);
    account.update(&fixture.admin).await?;

    let mut viewer = server(&boot);
    viewer.save_cookies();
    select_request_household(&mut viewer, &fixture, &boot).await?;
    let download = format!(
        "/households/{}/reports/health-history?person_id={}",
        fixture.household.slug, fixture.account.person_id
    );
    let before = Utc::now().with_timezone(&household_zone).date_naive();
    let response = viewer.get(&download).await;
    let after = Utc::now().with_timezone(&household_zone).date_naive();
    assert_eq!(response.status_code(), 200);
    assert_eq!(response.header("content-type"), "application/pdf");
    let disposition = response.header("content-disposition");
    let filename = disposition.to_str()?;
    assert!(
        [before, after].into_iter().any(|end| {
            let start = end.checked_sub_months(Months::new(12)).unwrap();
            filename.contains(&format!("medtracker-health-history-{start}-to-{end}.pdf"))
        }),
        "the download must use the household care calendar: {filename}"
    );
    close_request(fixture, boot).await;
    Ok(())
}
