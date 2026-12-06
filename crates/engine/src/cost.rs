//! What using an account costs, and which account a seat should use.
//!
//! Customers bring accounts of different kinds: subscriptions with an
//! allowance, prepaid credits, services billed per use, and models that
//! run on their own PC. Their costs are not in one unit, so the engine
//! keeps each in its own and says how every figure is known. A figure is
//! never shown as more certain than it is.

use serde::{Deserialize, Serialize};

use crate::tools::Usage;

/// How an account is paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Billing {
    /// Runs on the customer's own PC. Costs time, not money.
    Local,
    /// A flat fee with an allowance that fills up again.
    Subscription,
    /// Credits bought in advance.
    PrepaidCredits,
    /// Billed for what each session uses.
    PayPerUse,
}

/// How a figure is known, from most to least certain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Basis {
    /// The engine read it before and after a session.
    Measured,
    /// The tool said so about its own session.
    Reported,
    /// Worked out from the provider's price list.
    PriceList,
    /// Worked out from a price the customer typed in.
    Entered,
    /// Worked out from earlier sessions of the same kind.
    Estimated,
}

/// What a service charges for a million tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub input_per_million: f64,
    pub output_per_million: f64,
    /// For input the service had already seen. Charged as fresh input when
    /// the service names no separate price.
    pub cached_input_per_million: Option<f64>,
    /// For example `USD`.
    pub currency: String,
    /// `PriceList` or `Entered`.
    pub basis: Basis,
}

impl Price {
    /// The money a session's tokens cost at this price.
    pub fn money_for(&self, usage: &Usage) -> f64 {
        // The input count includes the cached part.
        let cached = usage.cached_input_tokens.min(usage.input_tokens);
        let fresh = usage.input_tokens - cached;
        let cached_price = self
            .cached_input_per_million
            .unwrap_or(self.input_per_million);
        (fresh as f64 * self.input_per_million
            + cached as f64 * cached_price
            + usage.output_tokens as f64 * self.output_per_million)
            / 1_000_000.0
    }
}

/// A cost in one unit, with how it is known.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Amount {
    pub value: f64,
    pub basis: Basis,
}

/// What one session, or one work package, costs. Only the units that
/// apply to the account are filled in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cost {
    /// Money, in the account's currency.
    pub money: Option<Amount>,
    /// Share of a subscription's allowance, in percent of the window.
    pub allowance_percent: Option<Amount>,
    pub credits: Option<Amount>,
}

/// What one session cost, from what was read around it.
pub fn session_cost(
    billing: Billing,
    usage: &Usage,
    reported_money: Option<f64>,
    price: Option<&Price>,
    allowance_left: Option<(f64, f64)>,
    credits: Option<(f64, f64)>,
) -> Cost {
    let used = |(before, after): (f64, f64), basis| {
        // A window that started again in between says nothing.
        (before >= after).then_some(Amount {
            value: before - after,
            basis,
        })
    };
    match billing {
        Billing::Local => Cost::default(),
        Billing::Subscription => Cost {
            allowance_percent: allowance_left.and_then(|pair| used(pair, Basis::Measured)),
            ..Cost::default()
        },
        Billing::PrepaidCredits => Cost {
            credits: credits.and_then(|pair| used(pair, Basis::Measured)),
            ..Cost::default()
        },
        Billing::PayPerUse => Cost {
            money: reported_money
                .map(|value| Amount {
                    value,
                    basis: Basis::Reported,
                })
                .or_else(|| {
                    price.map(|p| Amount {
                        value: p.money_for(usage),
                        basis: p.basis,
                    })
                }),
            ..Cost::default()
        },
    }
}

/// One account and model a seat could use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// What the customer sees, for example `Codex, GPT-6.2-Sol`.
    pub name: String,
    pub billing: Billing,
    /// Whether this model passed the interview for the seat's role.
    pub passed: bool,
    /// What one work package of this role is expected to cost here.
    pub expected: Cost,
    /// Subscription: percent of the allowance still left.
    pub allowance_left_percent: Option<f64>,
    /// Subscription: percent of the allowance the customer keeps for
    /// their own work.
    pub kept_for_customer_percent: f64,
    /// Prepaid: credits left.
    pub credits_left: Option<f64>,
}

/// The decision for one seat, with the reason as it goes into the records.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// Position in the list of candidates.
    pub index: usize,
    pub why: String,
}

/// Why a candidate cannot be used right now, if it cannot.
fn ruled_out(c: &Candidate, money_left: f64) -> Option<&'static str> {
    if !c.passed {
        return Some("did not pass the interview for this role");
    }
    match c.billing {
        Billing::Local => None,
        Billing::Subscription => {
            let need = c.expected.allowance_percent.map_or(0.0, |a| a.value);
            match c.allowance_left_percent {
                None => Some("does not report how much of its allowance is left"),
                Some(left) if left - need < c.kept_for_customer_percent => {
                    Some("would use the part of the allowance you keep for yourself")
                }
                Some(_) => None,
            }
        }
        Billing::PrepaidCredits => match (c.credits_left, c.expected.credits) {
            (Some(left), Some(need)) if left >= need.value => None,
            (Some(_), Some(_)) => Some("has too few credits left"),
            _ => Some("its cost in credits is not known"),
        },
        Billing::PayPerUse => match c.expected.money {
            None => Some("its price is not known"),
            Some(need) if need.value > money_left => Some("would go over the money budget"),
            Some(_) => None,
        },
    }
}

/// Chooses the account and model for a seat. What is already paid for is
/// used first: a local model, then a subscription, then prepaid credits,
/// and only then a service billed per use, within the money budget the
/// customer approved. Within one kind, the cheapest wins. A model whose
/// cost is not known is never chosen.
pub fn choose(candidates: &[Candidate], money_left: f64) -> Option<Choice> {
    let rank = |b: Billing| match b {
        Billing::Local => 0,
        Billing::Subscription => 1,
        Billing::PrepaidCredits => 2,
        Billing::PayPerUse => 3,
    };
    let expense = |c: &Candidate| match c.billing {
        Billing::Local => 0.0,
        Billing::Subscription => c.expected.allowance_percent.map_or(0.0, |a| a.value),
        Billing::PrepaidCredits => c.expected.credits.map_or(0.0, |a| a.value),
        Billing::PayPerUse => c.expected.money.map_or(0.0, |a| a.value),
    };
    let (index, chosen) = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| ruled_out(c, money_left).is_none())
        .min_by(|(_, a), (_, b)| {
            rank(a.billing)
                .cmp(&rank(b.billing))
                .then(expense(a).total_cmp(&expense(b)))
        })?;
    let why = match chosen.billing {
        Billing::Local => "passed the interview and runs on this PC at no charge".to_string(),
        Billing::Subscription => format!(
            "passed the interview and uses a subscription you already pay for, with {:.0}% of its allowance left",
            chosen.allowance_left_percent.unwrap_or_default()
        ),
        Billing::PrepaidCredits => {
            "passed the interview and uses credits you already bought".to_string()
        }
        Billing::PayPerUse => {
            "passed the interview and is the cheapest within your money budget; nothing already paid for could be used"
                .to_string()
        }
    };
    Some(Choice { index, why })
}

/// Every candidate that was not chosen, with the reason, for the records.
pub fn not_chosen(candidates: &[Candidate], money_left: f64) -> Vec<(String, String)> {
    let chosen = choose(candidates, money_left).map(|c| c.index);
    candidates
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != chosen)
        .map(|(_, c)| {
            let why = ruled_out(c, money_left).unwrap_or("another one costs less");
            (c.name.clone(), why.to_string())
        })
        .collect()
}

/// How many points a subscription's reported percentage must have moved
/// before its size counts as known rather than guessed. Tools report whole
/// points, so a smaller movement is mostly rounding.
pub const RELIABLE_POINTS: f64 = 5.0;

/// Learns how many tokens a subscription's allowance holds, by setting the
/// tokens the engine used against the percentage the tool reports. What
/// the customer uses themselves in the same time moves the percentage as
/// well, so the result is a lower bound of the allowance's size.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AllowanceTracker {
    /// Tokens used in the sessions counted so far.
    pub tokens: u64,
    /// Percentage points of the allowance those sessions used.
    pub points: f64,
    /// How many sessions were counted.
    pub sessions: u32,
}

impl AllowanceTracker {
    /// Counts one session. A session during which the allowance started
    /// again says nothing and is left out.
    pub fn add(&mut self, usage: &Usage, left_before: f64, left_after: f64) {
        if left_after > left_before {
            return;
        }
        self.tokens += usage.input_tokens + usage.output_tokens;
        self.points += left_before - left_after;
        self.sessions += 1;
    }

    /// Tokens in the whole allowance window. `Measured` once the
    /// percentage has moved enough, `Estimated` before that, and nothing
    /// while it has not moved at all.
    pub fn window_tokens(&self) -> Option<Amount> {
        (self.points > 0.0).then(|| Amount {
            value: self.tokens as f64 / self.points * 100.0,
            basis: if self.points >= RELIABLE_POINTS {
                Basis::Measured
            } else {
                Basis::Estimated
            },
        })
    }
}

/// Tokens a subscription allows in a month of 30 days, from the size of
/// one allowance window and how long the window lasts.
pub fn tokens_per_month(window_tokens: f64, window_minutes: f64) -> f64 {
    window_tokens * (30.0 * 24.0 * 60.0) / window_minutes
}

/// What a million tokens cost on a subscription: its monthly fee spread
/// over the tokens it really allows in a month.
pub fn subscription_price_per_million(fee_per_month: f64, tokens_per_month: f64) -> f64 {
    fee_per_month / tokens_per_month * 1_000_000.0
}

/// One way to get the remaining work done, for the customer to choose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub name: String,
    pub days: f64,
    /// Money spent on top of what is already paid for.
    pub extra_money: f64,
    /// The least certain figure the plan rests on.
    pub basis: Basis,
}

/// What the accounts already paid for can do in a day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paid {
    pub tokens_per_day: Amount,
}

/// A service billed per use that could take over part of the work.
#[derive(Debug, Clone, PartialEq)]
pub struct PerUse {
    pub name: String,
    pub price_per_million: Amount,
    /// Limited by how many seats may run at the same time.
    pub tokens_per_day: f64,
}

/// The plans to offer for the work that is left: as it is, on what is
/// already paid for, and one faster plan for each per-use service that
/// runs alongside. Nothing is offered while the figures are missing.
pub fn plans(work_tokens: Amount, paid: Option<Paid>, per_use: &[PerUse]) -> Vec<Plan> {
    let mut offered = Vec::new();
    let paid_rate = paid.map_or(0.0, |p| p.tokens_per_day.value);
    let paid_basis = paid.map_or(work_tokens.basis, |p| p.tokens_per_day.basis);
    if paid_rate > 0.0 {
        offered.push(Plan {
            name: "As it is, on what you already pay for".to_string(),
            days: work_tokens.value / paid_rate,
            extra_money: 0.0,
            basis: work_tokens.basis.max(paid_basis),
        });
    }
    for service in per_use {
        if service.tokens_per_day <= 0.0 {
            continue;
        }
        let days = work_tokens.value / (paid_rate + service.tokens_per_day);
        let bought = service.tokens_per_day * days;
        offered.push(Plan {
            name: format!("Faster, with {} alongside", service.name),
            days,
            extra_money: bought / 1_000_000.0 * service.price_per_million.value,
            basis: work_tokens
                .basis
                .max(paid_basis)
                .max(service.price_per_million.basis),
        });
    }
    offered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, cached: u64, output: u64) -> Usage {
        Usage {
            input_tokens: input,
            output_tokens: output,
            cached_input_tokens: cached,
        }
    }

    fn price(cached: Option<f64>) -> Price {
        Price {
            input_per_million: 2.0,
            output_per_million: 10.0,
            cached_input_per_million: cached,
            currency: "USD".into(),
            basis: Basis::PriceList,
        }
    }

    fn candidate(name: &str, billing: Billing) -> Candidate {
        Candidate {
            name: name.into(),
            billing,
            passed: true,
            expected: Cost::default(),
            allowance_left_percent: None,
            kept_for_customer_percent: 50.0,
            credits_left: None,
        }
    }

    fn amount(value: f64) -> Option<Amount> {
        Some(Amount {
            value,
            basis: Basis::Estimated,
        })
    }

    #[test]
    fn money_counts_cached_input_at_its_own_price() {
        let u = usage(1_000_000, 800_000, 100_000);
        // 200k fresh at 2, 800k cached at 0.2, 100k out at 10.
        assert!((price(Some(0.2)).money_for(&u) - 1.56).abs() < 1e-9);
        // Without a separate price, cached input is charged as fresh.
        assert!((price(None).money_for(&u) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_session_costs_in_the_unit_of_its_account() {
        let u = usage(1_000_000, 0, 0);
        let sub = session_cost(
            Billing::Subscription,
            &u,
            None,
            None,
            Some((92.0, 91.5)),
            None,
        );
        assert_eq!(
            sub.allowance_percent,
            Some(Amount {
                value: 0.5,
                basis: Basis::Measured
            })
        );
        assert_eq!(sub.money, None);

        let credits = session_cost(
            Billing::PrepaidCredits,
            &u,
            None,
            None,
            None,
            Some((75_000.0, 74_950.0)),
        );
        assert_eq!(credits.credits.unwrap().value, 50.0);

        // What the tool reports comes before the price list.
        let told = session_cost(
            Billing::PayPerUse,
            &u,
            Some(1.2),
            Some(&price(None)),
            None,
            None,
        );
        assert_eq!(told.money.unwrap().basis, Basis::Reported);
        let listed = session_cost(Billing::PayPerUse, &u, None, Some(&price(None)), None, None);
        assert_eq!(
            listed.money,
            Some(Amount {
                value: 2.0,
                basis: Basis::PriceList
            })
        );
        let unknown = session_cost(Billing::PayPerUse, &u, None, None, None, None);
        assert_eq!(unknown, Cost::default());
    }

    #[test]
    fn an_allowance_that_started_again_is_not_a_cost() {
        let u = usage(1, 0, 0);
        let cost = session_cost(
            Billing::Subscription,
            &u,
            None,
            None,
            Some((3.0, 100.0)),
            None,
        );
        assert_eq!(cost.allowance_percent, None);
    }

    #[test]
    fn what_is_already_paid_for_is_used_first() {
        let mut sub = candidate("Codex, Sol", Billing::Subscription);
        sub.allowance_left_percent = Some(92.0);
        sub.expected.allowance_percent = amount(1.0);
        let mut api = candidate("Router, Small", Billing::PayPerUse);
        api.expected.money = amount(0.01);
        let list = [api.clone(), sub.clone()];

        let choice = choose(&list, 5.0).unwrap();
        assert_eq!(list[choice.index].name, "Codex, Sol");
        assert!(choice.why.contains("92% of its allowance left"));
        assert_eq!(
            not_chosen(&list, 5.0),
            [(
                "Router, Small".to_string(),
                "another one costs less".to_string()
            )]
        );
    }

    #[test]
    fn the_part_kept_for_the_customer_is_not_used() {
        let mut sub = candidate("Codex, Sol", Billing::Subscription);
        sub.allowance_left_percent = Some(50.5);
        sub.expected.allowance_percent = amount(1.0);
        let mut cheap = candidate("Router, Small", Billing::PayPerUse);
        cheap.expected.money = amount(0.02);
        let mut dear = candidate("Router, Large", Billing::PayPerUse);
        dear.expected.money = amount(0.40);
        let list = [sub, dear, cheap];

        let choice = choose(&list, 5.0).unwrap();
        assert_eq!(list[choice.index].name, "Router, Small");
        assert!(
            choice
                .why
                .contains("nothing already paid for could be used")
        );
        let reasons = not_chosen(&list, 5.0);
        assert_eq!(
            reasons[0].1,
            "would use the part of the allowance you keep for yourself"
        );
        assert_eq!(reasons[1].1, "another one costs less");
    }

    #[test]
    fn unknown_cost_failed_interview_and_budget_rule_a_model_out() {
        let mut failed = candidate("Local, Tiny", Billing::Local);
        failed.passed = false;
        let no_price = candidate("Router, New", Billing::PayPerUse);
        let mut over = candidate("Router, Large", Billing::PayPerUse);
        over.expected.money = amount(3.0);
        let silent = candidate("Claude Code", Billing::Subscription);
        let mut few = candidate("Credits", Billing::PrepaidCredits);
        few.credits_left = Some(10.0);
        few.expected.credits = amount(50.0);
        let list = [failed, no_price, over, silent, few];

        assert_eq!(choose(&list, 1.0), None);
        let reasons: Vec<String> = not_chosen(&list, 1.0).into_iter().map(|r| r.1).collect();
        assert_eq!(
            reasons,
            [
                "did not pass the interview for this role",
                "its price is not known",
                "would go over the money budget",
                "does not report how much of its allowance is left",
                "has too few credits left",
            ]
        );
    }

    #[test]
    fn a_local_model_that_passes_comes_first() {
        let mut sub = candidate("Codex, Sol", Billing::Subscription);
        sub.allowance_left_percent = Some(92.0);
        let list = [sub, candidate("Local, Big", Billing::Local)];
        let choice = choose(&list, 0.0).unwrap();
        assert_eq!(list[choice.index].name, "Local, Big");
        assert!(choice.why.contains("at no charge"));
    }

    #[test]
    fn a_subscription_shows_its_size_once_the_percentage_has_moved() {
        let mut tracker = AllowanceTracker::default();
        assert_eq!(tracker.window_tokens(), None);

        // One point for two million tokens: a first guess.
        tracker.add(&usage(1_900_000, 0, 100_000), 92.0, 91.0);
        let guess = tracker.window_tokens().unwrap();
        assert_eq!(guess.value, 200_000_000.0);
        assert_eq!(guess.basis, Basis::Estimated);

        // The allowance started again during this session: not counted.
        tracker.add(&usage(500_000, 0, 0), 2.0, 100.0);
        assert_eq!(tracker.sessions, 1);

        // Five points in all: now it counts as measured.
        tracker.add(&usage(7_600_000, 0, 400_000), 91.0, 87.0);
        let known = tracker.window_tokens().unwrap();
        assert_eq!(known.value, 200_000_000.0);
        assert_eq!(known.basis, Basis::Measured);
    }

    #[test]
    fn a_subscription_has_a_price_per_token() {
        // A weekly allowance of 200 million tokens.
        let month = tokens_per_month(200_000_000.0, 7.0 * 24.0 * 60.0);
        assert!((month - 857_142_857.0).abs() < 1.0);
        // For a fee of 20 a month that is about 0.023 per million.
        let price = subscription_price_per_million(20.0, month);
        assert!((price - 0.02333).abs() < 0.0001);
    }

    #[test]
    fn the_customer_is_offered_the_slow_free_plan_and_faster_paid_ones() {
        let work = Amount {
            value: 300_000_000.0,
            basis: Basis::Estimated,
        };
        let paid = Paid {
            tokens_per_day: Amount {
                value: 30_000_000.0,
                basis: Basis::Measured,
            },
        };
        let router = PerUse {
            name: "Router, Large".into(),
            price_per_million: Amount {
                value: 3.0,
                basis: Basis::PriceList,
            },
            tokens_per_day: 70_000_000.0,
        };
        let offered = plans(work, Some(paid), std::slice::from_ref(&router));
        assert_eq!(offered.len(), 2);
        assert_eq!(offered[0].days, 10.0);
        assert_eq!(offered[0].extra_money, 0.0);
        assert_eq!(offered[0].basis, Basis::Estimated);
        // Together 100 million a day: 3 days, of which 210 million bought.
        assert_eq!(offered[1].name, "Faster, with Router, Large alongside");
        assert_eq!(offered[1].days, 3.0);
        assert!((offered[1].extra_money - 630.0).abs() < 1e-6);

        // With nothing paid for, only the per-use plan is offered; with no
        // figures, none.
        assert_eq!(plans(work, None, &[router]).len(), 1);
        assert!(plans(work, None, &[]).is_empty());
    }
}
