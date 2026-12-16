pub(super) mod preference {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "weekly_recap_preferences")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub membership_id: i64,
        pub household_id: i64,
        pub account_id: i64,
        pub membership_joined_at: DateTime,
        pub enabled_at: Option<DateTimeUtc>,
        pub evaluated_week: Option<Date>,
        pub next_check_at: DateTimeUtc,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub(super) mod delivery {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "weekly_recap_deliveries")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub membership_id: i64,
        pub household_id: i64,
        pub account_id: i64,
        pub week_start: Date,
        pub subscribed_at: DateTimeUtc,
        pub state: String,
        pub claim: Option<Uuid>,
        pub claim_until: Option<DateTimeUtc>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}
