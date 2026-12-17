pub(super) mod referral {
    use super::super::Status;
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "referrals")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub person_id: i64,
        pub title: String,
        pub status: Status,
    }

    #[derive(Clone, Copy, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub(super) mod entry {
    use super::super::{ClosureReason, Kind, Status};
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "referral_evidence")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub referral_id: Uuid,
        pub kind: Kind,
        pub status: Status,
        pub source: String,
        pub event_date: Option<String>,
        pub factual_update: Option<String>,
        pub private_notes: Option<String>,
        pub expected_window: Option<String>,
        pub closure_reason: Option<ClosureReason>,
        pub closure_wording: Option<String>,
        pub recorded_at: DateTimeUtc,
        pub recorded_by_account_id: i64,
        pub recorded_by_name: Option<String>,
    }

    #[derive(Clone, Copy, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}
