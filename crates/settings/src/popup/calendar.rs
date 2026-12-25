use super::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate};

fn first(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap()
}
fn grid(start: NaiveDate) -> [NaiveDate; 42] {
    let monday = start - Days::new(start.weekday().num_days_from_monday().into());
    std::array::from_fn(|i| monday + Days::new(i as u64))
}
fn move_month(start: NaiveDate, next: bool) -> NaiveDate {
    let month = Months::new(1);
    let new = if next {
        start.checked_add_months(month)
    } else {
        start.checked_sub_months(month)
    };
    new.filter(|d| (1..=9999).contains(&d.year()))
        .unwrap_or(start)
}
pub(super) fn month() -> impl IntoElement {
    let today = signal(Local::now().date_naive());
    let start = signal(first(today.get_untracked()));
    set_interval(Duration::from_secs(10), move || {
        let now = Local::now().date_naive();
        let old = today.get_untracked();
        if now != old {
            if start.get_untracked() == first(old) {
                start.set(first(now))
            }
            today.set(now);
        }
    });
    let prev = move || start.set(move_month(start.get_untracked(), false));
    let next = move || start.set(move_month(start.get_untracked(), true));
    let reset = move || start.set(first(today.get_untracked()));
    on_key("left", move |_| prev());
    on_key("right", move |_| next());
    on_key("home", move |_| reset());
    let mut heading = view().flex_row().items_center().h(px(30.));
    for label in ["一", "二", "三", "四", "五", "六", "日"] {
        heading = heading.child(
            view().flex_1().items_center().child(
                text(label)
                    .text_size(scaled_text(13.))
                    .text_color(move || palette().muted),
            ),
        );
    }
    view()
        .px_4()
        .py_3()
        .gap_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .child(
                    text(move || format!("{}年{}月", start.get().year(), start.get().month()))
                        .test_id("calendar-month")
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(scaled_text(16.))
                        .text_color(move || palette().text),
                )
                .child(icon::action(
                    palette,
                    "calendar-previous",
                    "上月",
                    Lucide::ChevronLeft,
                    prev,
                ))
                .child(icon::action(
                    palette,
                    "calendar-today",
                    "今天",
                    Lucide::CalendarDays,
                    reset,
                ))
                .child(icon::action(
                    palette,
                    "calendar-next",
                    "下月",
                    Lucide::ChevronRight,
                    next,
                )),
        )
        .child(heading)
        .child(dynamic(move || {
            let current = start.get();
            let mut calendar = view();
            for week in grid(current).as_chunks::<7>().0 {
                let mut row = view().flex_row().h(px(38.)).items_center();
                for &date in week {
                    let selected = date == today.get();
                    let active = date.month() == current.month();
                    row = row.child(
                        view().flex_1().items_center().child(
                            view()
                                .size(px(34.))
                                .rounded_lg()
                                .items_center()
                                .justify_center()
                                .bg(move || {
                                    if selected {
                                        palette().primary
                                    } else {
                                        palette().background
                                    }
                                })
                                .child(
                                    text(date.day().to_string())
                                        .text_size(scaled_text(14.))
                                        .label(format!(
                                            "{}{}年{}月{}日",
                                            if selected { "今天，" } else { "" },
                                            date.year(),
                                            date.month(),
                                            date.day()
                                        ))
                                        .text_color(move || {
                                            if selected {
                                                palette().on_primary
                                            } else if active {
                                                palette().text
                                            } else {
                                                palette().muted
                                            }
                                        }),
                                ),
                        ),
                    );
                }
                calendar = calendar.child(row);
            }
            calendar
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn six_weeks_include_leap_day_and_span_years() {
        let feb = NaiveDate::from_ymd_opt(2024, 2, 1).unwrap();
        let cells = grid(feb);
        assert_eq!(cells[0].to_string(), "2024-01-29");
        assert_eq!(cells[31].to_string(), "2024-02-29");
        assert_eq!(cells[41].to_string(), "2024-03-10");
        let jan = move_month(feb, false);
        assert_eq!(grid(jan)[0], jan);
        let dec = move_month(jan, false);
        assert_eq!(dec.year(), 2023);
        assert_eq!(move_month(dec, true), jan);
    }
}
