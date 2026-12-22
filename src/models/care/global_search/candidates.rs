use super::LIMIT;
use sea_orm::{
    ColumnTrait, EntityTrait, QueryFilter, QuerySelect, QueryTrait, Select,
    sea_query::{Asterisk, Expr, ExprTrait, Func, Order, WindowStatement},
};

pub(super) fn unicode(value: Expr) -> Expr {
    Func::cust("pg_catalog.octet_length")
        .arg(utf8(value.clone()))
        .ne(Func::char_length(value))
}

fn ascii_lower(value: Expr) -> Expr {
    Func::cust("pg_catalog.translate")
        .args([
            value,
            Expr::val("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            Expr::val("abcdefghijklmnopqrstuvwxyz"),
        ])
        .into()
}

pub(super) fn sort_key(value: Expr) -> Expr {
    utf8(ascii_lower(value))
}

fn utf8(value: Expr) -> Expr {
    Func::cust("pg_catalog.convert_to")
        .args([value, Expr::val("UTF8")])
        .into()
}

pub(super) fn ascii_match(value: Expr, lower: &str) -> Expr {
    Func::cust("pg_catalog.strpos")
        .args([ascii_lower(value), Expr::val(lower)])
        .gt(0)
}

pub(super) fn names<E: EntityTrait>(
    query: Select<E>,
    name: E::Column,
    id: E::Column,
    order: E::Column,
    lower: &str,
) -> Select<E> {
    let value = Expr::col(name.as_column_ref());
    let needs_rust = unicode(value.clone());
    let query = query
        .select_only()
        .columns([id, name])
        .filter(needs_rust.clone().or(ascii_match(value, lower)));
    first_with_unicode(query, needs_rust, [Expr::col(order.as_column_ref())])
}

pub(super) fn first_with_unicode<E: EntityTrait>(
    mut query: Select<E>,
    needs_rust: Expr,
    keys: impl IntoIterator<Item = Expr>,
) -> Select<E> {
    let mut window = WindowStatement::new();
    window.order_by_expr(needs_rust.clone(), Order::Asc);
    for key in keys {
        window.order_by_expr(key, Order::Asc);
    }
    let statement = QueryTrait::query(&mut query);
    statement.expr_as(needs_rust, "needs_rust").expr_window_as(
        Func::cust("pg_catalog.rank"),
        window,
        "source_position",
    );
    let ranked = statement.take();
    statement
        .column(Asterisk)
        .from_subquery(ranked, E::default())
        .and_where(Expr::col("needs_rust").or(Expr::col("source_position").lte(LIMIT as i64)));
    query
}
