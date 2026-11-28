//! The community: on the left the latest rides of those the player
//! follows, each with its bravo; on the right who asks to follow the
//! player, a search for other riders, and who follows whom.

use godot::builtin::Vector2;
use godot::classes::control::SizeFlags;
use godot::classes::{Button, HBoxContainer, VBoxContainer};
use godot::obj::{Gd, NewAlloc};
use rustine_game::i18n::t;
use rustine_game::menus::people::{bravo_count, feed_brief, notice_line};
use rustine_game::{tr, trn};
use rustine_net::social::{FeedRide, Relation, Rider};

use super::super::Action;
use super::super::ui::{
    Actions, BADGE, SOFT, Shell, TEXT, button, check, keyed, link, primary, row, spring, strong,
    text, word,
};

/// As many of what the player is told of as the page shows.
const NEWS_SHOWN: usize = 6;
use super::avatar::rider_button;
use super::{Context, Field, card, error, heading, input, muted, rule, spinner};

/// A rider in a line, a few words about them, and what can be done
/// about them.
fn person(
    context: &Context,
    rider: &Rider,
    notes: &[&str],
    deeds: Vec<Gd<Button>>,
    actions: &Actions,
) -> Gd<HBoxContainer> {
    let mut r = row();
    r.add_child(&rider_button(context, rider, 17, TEXT, actions));
    for note in notes {
        r.add_child(&word(note, 14, SOFT));
    }
    for deed in deeds {
        r.add_child(&deed);
    }
    r
}

/// The rides of those followed, with their bravos.
fn ride(context: &Context, one: &FeedRide, actions: &Actions) -> Gd<HBoxContainer> {
    let mut r = row();
    r.add_theme_constant_override("separation", 14);
    let mut words = VBoxContainer::new_alloc();
    words.add_theme_constant_override("separation", 2);
    words.set_h_size_flags(SizeFlags::EXPAND_FILL);
    words.add_child(&rider_button(context, &one.rider, 14, SOFT, actions));
    let mut title = strong(&one.title, 18, TEXT);
    title.set_clip_text(true);
    words.add_child(&title);
    words.add_child(&word(&feed_brief(one), 14, SOFT));
    r.add_child(&words);
    let given = one.bravos.given;
    let count = bravo_count(&one.bravos);
    let caption = if given {
        tr!("people.bravo_given", n = count)
    } else {
        tr!("people.bravo", n = count)
    };
    let action = Action::Bravo(one.id, !given);
    let mut cheer = if given {
        primary(&caption, true, actions, action)
    } else {
        button(&caption, true, actions, action)
    };
    cheer.set_custom_minimum_size(Vector2::new(150.0, 0.0));
    // As wide as the others, given or not.
    cheer.set_h_size_flags(SizeFlags::SHRINK_END);
    cheer.set_v_size_flags(SizeFlags::SHRINK_CENTER);
    r.add_child(&keyed(cheer, &format!("bravo {}", one.id)));
    r
}

/// A small button that does something about a rider: the focus comes
/// back to the button of the same `key` when the page is built again,
/// whatever it says then (`ui::keyed`).
fn deed(caption: &str, actions: &Actions, action: Action, key: &str) -> Gd<Button> {
    let mut b = button(caption, true, actions, action);
    b.add_theme_font_size_override("font_size", 15);
    keyed(b, key)
}

pub fn people(context: &Context, actions: &Actions) -> Shell {
    let m = context.menus;
    let p = &m.people;
    let mut shell = Shell::new(true, false);
    let mut columns = row();
    columns.add_theme_constant_override("separation", 18);
    columns.set_alignment(godot::classes::box_container::AlignmentMode::BEGIN);

    // The rides of those followed.
    let (mut panel, mut inside) = card(10);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    heading(&mut inside, t("people.feed"));
    match &p.feed {
        Some(feed) if feed.is_empty() => {
            let none = if p.circle.as_ref().is_some_and(|c| c.following.is_empty()) {
                t("people.feed_nobody")
            } else {
                t("people.feed_none")
            };
            muted(&mut inside, none);
        }
        Some(feed) => {
            for (k, one) in feed.iter().enumerate() {
                if k > 0 {
                    inside.add_child(&rule());
                }
                inside.add_child(&ride(context, one, actions));
            }
        }
        None if p.feed_failed => muted(&mut inside, t("people.failed")),
        None => spinner(&mut inside, ""),
    }
    let mut left = VBoxContainer::new_alloc();
    left.add_theme_constant_override("separation", 18);
    left.set_h_size_flags(SizeFlags::EXPAND_FILL);
    left.set_stretch_ratio(1.5);
    left.add_child(&panel);
    // Of what the player is told by mail, under the feed.
    if let Some(mails) = p.mails {
        let (mut panel, mut inside) = card(8);
        panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
        heading(&mut inside, t("people.mails"));
        inside.add_child(&check(
            t("people.mails_follows"),
            mails.follows,
            actions,
            Action::MailFollows,
        ));
        inside.add_child(&check(
            t("people.mails_bravos"),
            mails.bravos,
            actions,
            Action::MailBravos,
        ));
        // What a server before 0.50 does not mail.
        if let Some(firsts) = mails.firsts {
            inside.add_child(&check(
                t("people.mails_firsts"),
                firsts,
                actions,
                Action::MailFirsts,
            ));
        }
        if let Some(news) = mails.news {
            inside.add_child(&check(
                t("people.mails_news"),
                news,
                actions,
                Action::MailNews,
            ));
        }
        left.add_child(&panel);
    }
    columns.add_child(&left);

    // Who asks, who to look for, who follows whom.
    let (mut panel, mut inside) = card(8);
    panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
    panel.set_v_size_flags(SizeFlags::SHRINK_BEGIN);
    let b = &mut inside;
    error(b, &m.error);
    // What the player is told of, those not seen yet marked.
    if let Some(notices) = p.notices.as_ref().filter(|n| !n.notices.is_empty()) {
        heading(b, t("people.news"));
        for notice in notices.notices.iter().take(NEWS_SHOWN) {
            let mut r = row();
            let new = p.is_new(notice);
            r.add_child(&word(
                if new { "●" } else { " " },
                14,
                if new { BADGE } else { SOFT },
            ));
            let mut line = word(&notice_line(notice), 16, TEXT);
            line.set_clip_text(true);
            line.set_h_size_flags(SizeFlags::EXPAND_FILL);
            r.add_child(&line);
            b.add_child(&r);
        }
        b.add_child(&rule());
    }
    if let Some(circle) = &p.circle
        && !circle.requests.is_empty()
    {
        heading(b, t("people.requests"));
        for rider in &circle.requests {
            b.add_child(&person(
                context,
                rider,
                &[],
                vec![
                    deed(
                        t("people.accept"),
                        actions,
                        Action::LetFollow(rider.username.clone(), true),
                        &format!("accept {}", rider.username),
                    ),
                    deed(
                        t("people.refuse"),
                        actions,
                        Action::LetFollow(rider.username.clone(), false),
                        &format!("refuse {}", rider.username),
                    ),
                ],
                actions,
            ));
        }
        // Who says yes follows back at once, unless the box is unticked.
        if m.offers_follow_back() && p.may_follow_back() {
            b.add_child(&check(
                t("people.follow_back"),
                !p.follow_back_unticked,
                actions,
                Action::FollowBack,
            ));
        }
        muted(b, t("people.requests_note"));
    }

    heading(b, t("people.search"));
    let mut r = row();
    let mut field = VBoxContainer::new_alloc();
    field.set_h_size_flags(SizeFlags::EXPAND_FILL);
    input(
        &mut field,
        actions,
        Field::RiderSearch,
        "",
        &p.query,
        false,
        t("people.search_hint"),
        Some(Action::SearchRiders),
    );
    r.add_child(&field);
    let mut go = button(t("people.search_go"), true, actions, Action::SearchRiders);
    go.set_v_size_flags(SizeFlags::SHRINK_END);
    r.add_child(&go);
    b.add_child(&r);
    if let Some((typed, found)) = &p.found {
        if found.is_empty() {
            muted(b, &tr!("people.found_none", typed = typed));
        }
        for one in found {
            let name = one.rider.username.clone();
            let key = format!("found {name}");
            let mut deeds = Vec::new();
            match one.relation {
                Relation::Following => deeds.push(deed(
                    t("people.unfollow"),
                    actions,
                    Action::Follow(name, false),
                    &key,
                )),
                Relation::Asked => deeds.push(deed(
                    t("people.cancel"),
                    actions,
                    Action::Follow(name, false),
                    &key,
                )),
                Relation::None | Relation::Unknown => deeds.push(deed(
                    t("people.follow"),
                    actions,
                    Action::Follow(name, true),
                    &key,
                )),
            }
            let mut notes = Vec::new();
            if one.follows_you {
                notes.push(t("people.follows_you"));
            }
            if one.relation == Relation::Asked {
                notes.push(t("people.asked"));
            }
            b.add_child(&person(context, &one.rider, &notes, deeds, actions));
        }
    }

    match &p.circle {
        Some(circle) => {
            let lists = [
                (
                    &circle.following,
                    trn!("people.following", circle.following.len()),
                    t("people.unfollow"),
                    true,
                ),
                (
                    &circle.asked,
                    trn!("people.asked_list", circle.asked.len()),
                    t("people.cancel"),
                    true,
                ),
                (
                    &circle.followers,
                    trn!("people.followers", circle.followers.len()),
                    t("people.remove"),
                    false,
                ),
            ];
            for (riders, title, undo, mine) in lists {
                if riders.is_empty() {
                    continue;
                }
                b.add_child(&rule());
                heading(b, &title);
                for rider in riders {
                    let action = if mine {
                        Action::Follow(rider.username.clone(), false)
                    } else {
                        Action::LetFollow(rider.username.clone(), false)
                    };
                    let mut r = row();
                    r.add_child(&rider_button(context, rider, 16, TEXT, actions));
                    let key = format!("{action:?}");
                    r.add_child(&keyed(link(undo, 14, actions, action), &key));
                    b.add_child(&r);
                }
            }
            if circle.following.is_empty() && circle.followers.is_empty() {
                b.add_child(&text(t("people.how"), 15, SOFT));
            }
        }
        None if p.circle_failed => muted(b, t("people.failed")),
        None => spinner(b, ""),
    }
    let mut r = row();
    r.add_child(&spring());
    b.add_child(&r);
    columns.add_child(&panel);
    shell.body.add_child(&columns);
    shell
}
