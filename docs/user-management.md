# Manage People and Household Access

MedTracker keeps health records separate from sign-in access. A person can
have a medication record without having an account.

## People and accounts

A **person** is someone whose health and medication are tracked. Their profile
contains their date of birth, medication plans, dose history, and health
events.

An **account** lets someone sign in. An account joins a household through a
household membership. It can also be linked to a person when the account holder
manages their own medication.

A child or dependent adult usually has a person profile without a separate
sign-in.

## Person types

Choose the type that describes the person's support needs:

- **Adult:** an adult who can manage their own medication.
- **Minor:** a child who needs a parent or carer's support.
- **Dependent adult:** an adult who needs someone else to manage their
  medication.

Minors and dependent adults cannot be marked as having capacity to manage
their own medication. Assign at least one parent or carer before saving a
person who does not have capacity.

## Household roles

Your account can have a different role in each household.

| Role | What you can do |
| --- | --- |
| Member | View household care records and record doses and health events. |
| Administrator | Everything a member can do, plus manage household members, invitations, settings and audit records. |
| Owner | Everything an administrator can do, plus remove owner access while keeping at least one active owner. |

Your membership must be active. Access to one household does not give you access
to another.

## Managing a person's care

You can manage your own care. Managing someone else's care requires a current
guardian declaration; being an owner or administrator does not make you their
guardian. A care relationship label alone does not give that permission.

Household owners and administrators can use the guardian recovery journey for
an eligible minor who has no effective guardian.

Open **Care history** from a minor's person page when you have current
guardian authority. It shows recorded administrations, dose outcomes and
clinical notes across households. Household members continue to use the care
shared with their household.

To see your own care history after leaving a household, open **My taken-dose
history** in your profile, then choose **Care history**.

## Platform administrators

Platform administrators manage the installation's users and settings, recover
households without a usable owner, and import the NHS medicine catalogue.
Platform administration is separate from household roles.

Platform administrators need the household owner's approval for temporary
support access to household care records. Platform status alone does not give
them unrestricted access to everyone's care.

Open **Administration** from the main navigation. Household owners and
administrators can manage their household. System administrators can also open
**All accounts** in Users and see the service tabs, even without household
membership.

To import an NHS dm+d release, open **Administration → NHS dm+d** as a system
administrator. Household administration access alone is not enough.
See [NHS dm+d import instructions](nhs-dmd-integration.md#loco-migration-checkout).

### Appoint the first system administrator

An installation operator appoints an existing verified, enabled account with
the native bootstrap task. Use a separate operator process with the database
superuser connection supplied through the normal PostgreSQL configuration;
never give those credentials to the web server or worker.

```fish
rtk task host:platform-admin:bootstrap EMAIL=owner@example.com OPERATOR=installation-owner REASON='Initial system administrator'
```

The wrapper selects production explicitly. Use `BOOTSTRAP_ENVIRONMENT=development`
only when appointing an administrator in an isolated development installation.

The task records the operator and reason in the audit trail, leaves household
membership unchanged, and can safely be repeated for the same active administrator.
It refuses to appoint another account once a usable system administrator exists.
After bootstrap, administrators grant further access through **Administration → Users**,
with the normal fresh sign-in confirmation. This task does not create accounts,
change passwords or run migrations.

## Add a person

1. Open **People** and select **New Person**.
2. Enter the person's name and date of birth.
3. Choose the person type.
4. Confirm whether the person has capacity to manage their own medication.
5. Assign a parent or carer when the person needs support.
6. Select **Create Person**.

## Invite someone to the household

A household owner or administrator can invite an account and choose its
household role. Membership grants household-wide viewing and recording for
participating people, so invite only people who should have that access.

Review membership, participation and guardian authority when a care relationship
changes. Use individual accounts so actions remain attributable.

## Continue setup

- [Add their first medication](families/adding-first-medicine.md)
- [Record their first dose](families/taking-first-dose.md)
