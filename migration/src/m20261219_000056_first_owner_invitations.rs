use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table("first_owner_invitations")
                    .col(ColumnDef::new("household_id").big_integer().primary_key())
                    .col(ColumnDef::new("issuer_id").big_integer().not_null())
                    .col(ColumnDef::new("household_name").string_len(100).not_null())
                    .col(ColumnDef::new("email").string_len(254).not_null())
                    .col(
                        ColumnDef::new("token_digest")
                            .string_len(64)
                            .not_null()
                            .unique_key(),
                    )
                    .col(ColumnDef::new("expires_at").timestamp().not_null())
                    .col(ColumnDef::new("accepted_at").timestamp())
                    .index(Index::create().unique().col("household_name").col("email"))
                    .foreign_key(
                        ForeignKey::create()
                            .from("first_owner_invitations", "household_id")
                            .to("households", "id")
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from("first_owner_invitations", "issuer_id")
                            .to("accounts", "id"),
                    )
                    .to_owned(),
            )
            .await?;
        // SeaQuery does not express PostgreSQL RLS policies or column-level grants.
        manager.get_connection().execute_unprepared(
            "ALTER TABLE public.first_owner_invitations ENABLE ROW LEVEL SECURITY;
             ALTER TABLE public.first_owner_invitations FORCE ROW LEVEL SECURITY;
             REVOKE ALL ON public.first_owner_invitations FROM PUBLIC, med_tracker_app;
             GRANT SELECT, INSERT ON public.first_owner_invitations TO med_tracker_app;
             GRANT UPDATE(accepted_at,token_digest,expires_at,issuer_id) ON public.first_owner_invitations TO med_tracker_app;
             CREATE POLICY first_owner_read ON public.first_owner_invitations FOR SELECT TO med_tracker_app
             USING (EXISTS (SELECT 1 FROM public.platform_admins a WHERE a.account_id = med_tracker.current_account_id() AND a.status = 'active')
                 OR token_digest = current_setting('med_tracker.current_invitation_token_digest', true));
             CREATE POLICY first_owner_issue ON public.first_owner_invitations FOR INSERT TO med_tracker_app
             WITH CHECK (issuer_id = med_tracker.current_account_id() AND accepted_at IS NULL AND EXISTS
                 (SELECT 1 FROM public.platform_admins a WHERE a.account_id = issuer_id AND a.status = 'active'));
             CREATE POLICY first_owner_accept ON public.first_owner_invitations FOR UPDATE TO med_tracker_app
             USING (accepted_at IS NULL AND expires_at > timezone('UTC',CURRENT_TIMESTAMP)
                 AND token_digest = current_setting('med_tracker.current_invitation_token_digest', true)
                 AND EXISTS (SELECT 1 FROM public.accounts a WHERE a.id = med_tracker.current_account_id()
                     AND a.active AND a.status = 1 AND a.email = first_owner_invitations.email))
             WITH CHECK (accepted_at IS NOT NULL AND token_digest = current_setting('med_tracker.current_invitation_token_digest', true));
             CREATE POLICY first_owner_renew ON public.first_owner_invitations FOR UPDATE TO med_tracker_app
             USING (accepted_at IS NULL AND expires_at <= timezone('UTC',CURRENT_TIMESTAMP)
                 AND EXISTS (SELECT 1 FROM public.platform_admins a WHERE a.account_id = med_tracker.current_account_id() AND a.status = 'active'))
             WITH CHECK (accepted_at IS NULL AND issuer_id = med_tracker.current_account_id()
                 AND EXISTS (SELECT 1 FROM public.platform_admins a WHERE a.account_id = issuer_id AND a.status = 'active'));",
        ).await?;
        Ok(())
    }

    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "Destructive migration commands are disabled".into(),
        ))
    }
}
