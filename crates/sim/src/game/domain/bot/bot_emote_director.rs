//! Port of `J/game/domain/bot/BotEmoteDirector.java`.

use crate::game::domain::bot::bot_persona::BotTemperament;
use crate::game::dto::Emote;
use crate::game::util::random::{JavaRandom, RandomGenerator};

/// What the bot is reacting to on its own. Each one spends its own per-match budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    Greeting,
    Ahead,
    Behind,
}

/// Earliest the greeting may land after the first frame, and how far past that it may slide.
pub const GREETING_MIN_DELAY_MILLIS: i64 = 3_000;
pub const GREETING_DELAY_SPREAD_MILLIS: i64 = 5_000;

/// Gap between two situational emotes, on top of the cooldown every side has.
pub const MIN_GAP_MILLIS: i64 = 20_000;
pub const GAP_SPREAD_MILLIS: i64 = 10_000;

/// How long the bot waits before answering, so the answer reads as a pause and not a reflex.
pub const REPLY_MIN_DELAY_MILLIS: i64 = 800;
pub const REPLY_DELAY_SPREAD_MILLIS: i64 = 1_700;

/// Gap between two replies. A human working through the emote wheel gets one answer, not five.
pub const REPLY_GAP_MILLIS: i64 = 8_000;

/// Emotes one bot may send in one match, replies and the greeting included.
pub const MATCH_BUDGET: i32 = 6;

/// Of those, how many the bot may send on its own account.
pub const SITUATIONAL_MATCH_BUDGET: i32 = 4;

/// Of those, how many may be answers to the other side.
pub const REPLY_BUDGET: i32 = 2;

/// Emotes one situation may produce in one match.
pub const SITUATION_BUDGET: i32 = 2;

/// How often the bot looks at the score once it is allowed to speak again.
pub const CONSIDER_INTERVAL_MILLIS: i64 = 2_000;

/// One side counts as clearly ahead once the other is under this share of its health.
pub const CLEAR_LEAD_RATIO: f64 = 0.7;

/// The cooldown the session enforces on every side. The director spaces its own sends by the
/// same amount, so an answer that comes due right behind a greeting waits a moment instead of
/// being dropped on arrival.
pub const SERVER_COOLDOWN_MILLIS: i64 = 3_000;

/// `Emote.values()`: declaration order, which is the column order of every weight row below.
const EMOTES: [Emote; 5] = [
    Emote::Laugh,
    Emote::Greet,
    Emote::Taunt,
    Emote::Cry,
    Emote::Surprised,
];

/// One weight per emote in [`EMOTES`] order. A fixed-size array makes a sixth emote a compile
/// error here, which is what Java's class-load check (`requireFullRow`) guards against.
type Weights = [f64; 5];

/// Weight per emote - Laugh, Greet, Taunt, Cry, Surprised - for each of the three situations and
/// for each emote the opponent may send, plus the chance the bot speaks at all. A row of zeros
/// means it says nothing to that.
struct Profile {
    rate: f64,
    reply_rate: f64,
    greeting: Weights,
    ahead: Weights,
    behind: Weights,
    /// One row per incoming emote, in [`EMOTES`] order.
    reply: [Weights; 5],
}

impl Profile {
    fn weights(&self, situation: Situation) -> &Weights {
        match situation {
            Situation::Greeting => &self.greeting,
            Situation::Ahead => &self.ahead,
            Situation::Behind => &self.behind,
        }
    }

    fn reply_to(&self, incoming: Emote) -> &Weights {
        &self.reply[incoming as usize]
    }
}

//                                         Laugh  Greet  Taunt  Cry  Surprised
const WARM: Profile = Profile {
    rate: 0.8,
    reply_rate: 0.95,
    greeting: [0.0, 1.0, 0.0, 0.0, 0.0],
    ahead: [3.0, 0.0, 0.0, 0.0, 1.0],
    behind: [0.0, 0.0, 0.0, 1.0, 2.0],
    reply: [
        /* to Laugh     */ [4.0, 0.0, 0.0, 0.0, 1.0],
        /* to Greet     */ [0.0, 5.0, 0.0, 0.0, 0.0],
        /* to Taunt     */ [3.0, 0.0, 0.0, 0.0, 1.0],
        /* to Cry       */ [0.0, 1.0, 0.0, 0.0, 2.0],
        /* to Surprised */ [1.0, 0.0, 0.0, 0.0, 3.0],
    ],
};

const SMUG: Profile = Profile {
    rate: 0.9,
    reply_rate: 0.85,
    greeting: [1.0, 2.0, 0.0, 0.0, 0.0],
    ahead: [1.0, 0.0, 4.0, 0.0, 0.0],
    behind: [0.0, 0.0, 0.0, 1.0, 2.0],
    reply: [
        /* to Laugh     */ [4.0, 0.0, 0.0, 0.0, 0.0],
        /* to Greet     */ [2.0, 3.0, 0.0, 0.0, 0.0],
        /* to Taunt     */ [1.0, 0.0, 4.0, 0.0, 0.0],
        /* to Cry       */ [1.0, 0.0, 3.0, 0.0, 0.0],
        /* to Surprised */ [3.0, 0.0, 1.0, 0.0, 0.0],
    ],
};

const TIMID: Profile = Profile {
    rate: 0.7,
    reply_rate: 0.8,
    greeting: [0.0, 1.0, 0.0, 0.0, 0.0],
    ahead: [1.0, 0.0, 0.0, 0.0, 2.0],
    behind: [0.0, 0.0, 0.0, 3.0, 2.0],
    reply: [
        /* to Laugh     */ [3.0, 0.0, 0.0, 0.0, 1.0],
        /* to Greet     */ [0.0, 4.0, 0.0, 0.0, 1.0],
        /* to Taunt     */ [0.0, 0.0, 0.0, 3.0, 1.0],
        /* to Cry       */ [0.0, 0.0, 0.0, 4.0, 0.0],
        /* to Surprised */ [0.0, 0.0, 0.0, 1.0, 4.0],
    ],
};

const STOIC: Profile = Profile {
    rate: 0.15,
    reply_rate: 0.2,
    greeting: [0.0, 1.0, 0.0, 0.0, 0.0],
    ahead: [0.0, 0.0, 0.0, 0.0, 0.0],
    behind: [0.0, 0.0, 0.0, 0.0, 0.0],
    reply: [
        /* to Laugh     */ [1.0, 0.0, 0.0, 0.0, 0.0],
        /* to Greet     */ [0.0, 1.0, 0.0, 0.0, 0.0],
        /* to Taunt     */ [0.0, 0.0, 0.0, 0.0, 0.0],
        /* to Cry       */ [0.0, 0.0, 0.0, 0.0, 0.0],
        /* to Surprised */ [0.0, 0.0, 0.0, 0.0, 0.0],
    ],
};

fn profile_of(temperament: BotTemperament) -> &'static Profile {
    match temperament {
        BotTemperament::Warm => &WARM,
        BotTemperament::Smug => &SMUG,
        BotTemperament::Timid => &TIMID,
        BotTemperament::Stoic => &STOIC,
    }
}

/// An emote the opponent sent, waiting out the pause before the bot answers it.
#[derive(Debug, Clone, Copy)]
struct PendingReply {
    incoming: Emote,
    due_at_millis: i64,
}

/// Decides when a bot sends an emote and which one, from its temperament, the health on both
/// sides, and what the opponent just sent it.
///
/// Four things produce an emote: the greeting a few seconds into the match, being clearly ahead,
/// being clearly behind, and answering an emote from the other side. The temperament picks the
/// emote within each of them and how often the bot speaks at all - that is the whole profile
/// table above, which is why the database stores only the name.
///
/// What keeps this from reading as a machine is the limits rather than the wording. A bot sends
/// at most [`MATCH_BUDGET`] emotes in a match, of which at most [`REPLY_BUDGET`] are replies and
/// at most [`SITUATIONAL_MATCH_BUDGET`] are its own, waits at least [`MIN_GAP_MILLIS`] between
/// two situational ones, and spends a separate budget per situation so a long lead produces two
/// taunts rather than a stream of them. Every delay carries jitter, so neither the greeting nor
/// an answer lands on the same second of every match.
///
/// A reply is deliberately outside the situational gap. The greeting goes out three to eight
/// seconds in, and a human greeting back at ten seconds would fall inside a twenty second gap -
/// the bot would stare past an outstretched hand, which reads worse than never greeting at all.
/// Replies carry their own budget and their own shorter gap instead, and win whenever both come
/// due.
///
/// Called from the loop thread only - by `BotAgent::update_emote` every frame and by
/// `BotAgent::on_opponent_emote` from an action the input thread queued - and holds its
/// per-match state in plain fields for that reason.
///
/// Randomness: Java draws from `ThreadLocalRandom` and offers an overload taking a seeded
/// `Random`. Here the director owns an injected generator (`new` seeds from entropy,
/// `with_random` takes one) and the `_with` methods take an explicit generator for tests.
pub struct BotEmoteDirector {
    profile: &'static Profile,
    random: Option<Box<dyn RandomGenerator + Send>>,

    clock_started: bool,
    greeting_at_millis: i64,
    greeting_settled: bool,
    next_allowed_at_millis: i64,
    next_consider_at_millis: i64,
    next_reply_allowed_at_millis: i64,
    last_sent_at_millis: i64,
    pending_reply: Option<PendingReply>,
    sent_count: i32,
    situational_sent_count: i32,
    reply_sent_count: i32,
    sent_per_situation: [i32; 3],
}

impl BotEmoteDirector {
    pub fn new(temperament: BotTemperament) -> Self {
        Self::with_random(temperament, Box::new(JavaRandom::from_entropy()))
    }

    pub fn with_random(
        temperament: BotTemperament,
        random: Box<dyn RandomGenerator + Send>,
    ) -> Self {
        Self {
            profile: profile_of(temperament),
            random: Some(random),
            clock_started: false,
            greeting_at_millis: 0,
            greeting_settled: false,
            next_allowed_at_millis: 0,
            next_consider_at_millis: 0,
            next_reply_allowed_at_millis: 0,
            last_sent_at_millis: i64::MIN / 2,
            pending_reply: None,
            sent_count: 0,
            situational_sent_count: 0,
            reply_sent_count: 0,
            sent_per_situation: [0; 3],
        }
    }

    /// The emote the bot sends on this frame, or `None` for the usual answer of saying nothing.
    pub fn next_emote(&mut self, now_millis: i64, own_hp: i32, enemy_hp: i32) -> Option<Emote> {
        let mut random = self.take_random();
        let emote = self.next_emote_with(now_millis, own_hp, enemy_hp, random.as_mut());
        self.random = Some(random);
        emote
    }

    pub fn next_emote_with(
        &mut self,
        now_millis: i64,
        own_hp: i32,
        enemy_hp: i32,
        random: &mut dyn RandomGenerator,
    ) -> Option<Emote> {
        if !self.clock_started {
            self.start_clock(now_millis, random);
        }
        if self.sent_count >= MATCH_BUDGET
            || now_millis < self.last_sent_at_millis + SERVER_COOLDOWN_MILLIS
        {
            return None;
        }

        // An answer outranks anything the bot wanted to say on its own. A bot that ignores the
        // hand held out to it so it can announce that it is winning is the wrong bot.
        if let Some(reply) = self.reply_if_due(now_millis, random) {
            return Some(reply);
        }

        if let Some(greeting) = self.greeting_if_due(now_millis, random) {
            return Some(greeting);
        }

        if self.situational_sent_count >= SITUATIONAL_MATCH_BUDGET
            || now_millis < self.next_allowed_at_millis
            || now_millis < self.next_consider_at_millis
        {
            return None;
        }
        self.next_consider_at_millis = now_millis + CONSIDER_INTERVAL_MILLIS;

        let situation = situation_for(own_hp, enemy_hp)?;
        if !self.has_budget(situation) || random.next_double() >= self.profile.rate {
            return None;
        }
        self.take(situation, now_millis, random)
    }

    /// Tells the director that the other side just emoted at this bot. The answer itself goes
    /// out through [`next_emote`](Self::next_emote) a beat later, so the bot answers after a
    /// pause rather than in the same instant.
    pub fn on_opponent_emote(&mut self, emote: Emote, now_millis: i64) {
        let mut random = self.take_random();
        self.on_opponent_emote_with(Some(emote), now_millis, random.as_mut());
        self.random = Some(random);
    }

    /// `emote` is `None` where Java passes `null`.
    pub fn on_opponent_emote_with(
        &mut self,
        emote: Option<Emote>,
        now_millis: i64,
        random: &mut dyn RandomGenerator,
    ) {
        if !self.clock_started {
            self.start_clock(now_millis, random);
        }
        let Some(emote) = emote else {
            return;
        };
        if self.pending_reply.is_some()
            || self.reply_sent_count >= REPLY_BUDGET
            || self.sent_count >= MATCH_BUDGET
            || now_millis < self.next_reply_allowed_at_millis
        {
            return;
        }
        self.pending_reply = Some(PendingReply {
            incoming: emote,
            due_at_millis: now_millis
                + REPLY_MIN_DELAY_MILLIS
                + jitter(random, REPLY_DELAY_SPREAD_MILLIS),
        });
    }

    fn take_random(&mut self) -> Box<dyn RandomGenerator + Send> {
        self.random
            .take()
            .expect("the generator is only out while a call is running")
    }

    // The clock starts on the first frame the director sees rather than at construction. For a
    // practice match that is the first tick of the loop; for a bot that takes over a
    // disconnected player mid-match it is the takeover, and the greeting is the bot saying hello
    // as it sits down. Situational emotes wait out one full gap, which leaves the greeting the
    // opening word.
    fn start_clock(&mut self, now_millis: i64, random: &mut dyn RandomGenerator) {
        self.clock_started = true;
        self.greeting_at_millis =
            now_millis + GREETING_MIN_DELAY_MILLIS + jitter(random, GREETING_DELAY_SPREAD_MILLIS);
        self.next_allowed_at_millis = now_millis + MIN_GAP_MILLIS;
    }

    fn reply_if_due(&mut self, now_millis: i64, random: &mut dyn RandomGenerator) -> Option<Emote> {
        let pending = self.pending_reply?;
        if now_millis < pending.due_at_millis {
            return None;
        }
        self.pending_reply = None;

        // Whether the bot answers or lets it pass, the next answer waits out the gap. Otherwise a
        // temperament that declines one emote would simply answer the next one of the burst.
        self.next_reply_allowed_at_millis = now_millis + REPLY_GAP_MILLIS;
        if self.reply_sent_count >= REPLY_BUDGET || random.next_double() >= self.profile.reply_rate
        {
            return None;
        }

        let emote = pick(self.profile.reply_to(pending.incoming), random)?;
        self.reply_sent_count += 1;
        self.record_sent(now_millis);
        Some(emote)
    }

    // The greeting gets one chance. A temperament that does not take it stays quiet for the rest
    // of the match rather than greeting late, which is what makes a STOIC greeting occasional.
    fn greeting_if_due(
        &mut self,
        now_millis: i64,
        random: &mut dyn RandomGenerator,
    ) -> Option<Emote> {
        if self.greeting_settled
            || now_millis < self.greeting_at_millis
            || self.situational_sent_count >= SITUATIONAL_MATCH_BUDGET
        {
            return None;
        }
        self.greeting_settled = true;
        if random.next_double() >= self.profile.rate {
            return None;
        }
        self.take(Situation::Greeting, now_millis, random)
    }

    fn take(
        &mut self,
        situation: Situation,
        now_millis: i64,
        random: &mut dyn RandomGenerator,
    ) -> Option<Emote> {
        let emote = pick(self.profile.weights(situation), random)?;
        self.situational_sent_count += 1;
        self.sent_per_situation[situation as usize] += 1;
        self.next_allowed_at_millis =
            now_millis + MIN_GAP_MILLIS + jitter(random, GAP_SPREAD_MILLIS);
        self.record_sent(now_millis);
        Some(emote)
    }

    fn record_sent(&mut self, now_millis: i64) {
        self.sent_count += 1;
        self.last_sent_at_millis = now_millis;
    }

    fn has_budget(&self, situation: Situation) -> bool {
        self.sent_per_situation[situation as usize] < SITUATION_BUDGET
    }
}

// A dead side is a finished match, not a situation to react to.
fn situation_for(own_hp: i32, enemy_hp: i32) -> Option<Situation> {
    if own_hp <= 0 || enemy_hp <= 0 {
        return None;
    }
    if (enemy_hp as f64) < own_hp as f64 * CLEAR_LEAD_RATIO {
        return Some(Situation::Ahead);
    }
    if (own_hp as f64) < enemy_hp as f64 * CLEAR_LEAD_RATIO {
        return Some(Situation::Behind);
    }
    None
}

fn pick(weights: &Weights, random: &mut dyn RandomGenerator) -> Option<Emote> {
    let mut total = 0.0;
    for weight in weights {
        total += weight;
    }
    if total <= 0.0 {
        return None;
    }

    let mut roll = random.next_double() * total;
    for (index, weight) in weights.iter().enumerate() {
        roll -= weight;
        if roll < 0.0 {
            return Some(EMOTES[index]);
        }
    }
    Some(EMOTES[EMOTES.len() - 1])
}

fn jitter(random: &mut dyn RandomGenerator, spread_millis: i64) -> i64 {
    (random.next_double() * spread_millis as f64) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    // 성향 표와 횟수 제한을 고정한다. 한 판을 100밀리초 간격으로 돌려 실제 loop 처럼 매
    // frame 물어보고, seed 를 고정한 JavaRandom 으로 같은 판이 다시 나오게 한다.
    const TICK_MILLIS: i64 = 100;
    const MATCH_MILLIS: i64 = 300_000;
    const FULL_HP: i32 = 1_000;
    const LOW_HP: i32 = 400;
    const MATCH_COUNT: usize = 200;

    // 사람이 이 시각에 emote 를 보냈다는 뜻. 시각은 tick 간격의 배수여야 한다.
    struct Incoming {
        at_millis: i64,
        emote: Emote,
    }

    #[derive(Debug, Clone, Copy)]
    struct Sent {
        at_millis: i64,
        emote: Emote,
    }

    /// 그 시각의 `{봇 체력, 상대 체력}`.
    type Health = fn(i64) -> [i32; 2];

    // 체력이 팽팽한 판. 인사 말고는 쓸 상황이 없다.
    const EVEN: Health = |_| [FULL_HP, FULL_HP];

    // 봇이 판 내내 앞선다.
    const AHEAD: Health = |_| [FULL_HP, LOW_HP];

    // 봇이 판 내내 밀린다.
    const BEHIND: Health = |_| [LOW_HP, FULL_HP];

    // 절반까지 앞서다가 뒤집힌다. 두 상황이 한 판에 다 열린다.
    const SWINGING: Health = |now| {
        if now < MATCH_MILLIS / 2 {
            [FULL_HP, LOW_HP]
        } else {
            [LOW_HP, FULL_HP]
        }
    };

    // STOIC 은 인사만, 그것도 가끔 한다. WARM 과 같은 판을 200번 돌려 총량을 비교한다.
    #[test]
    fn stoic_stays_far_quieter_than_warm() {
        let warm_count = total_emotes(BotTemperament::Warm, SWINGING);
        let stoic_count = total_emotes(BotTemperament::Stoic, SWINGING);

        assert!(
            stoic_count < warm_count / 5,
            "stoic {stoic_count}, warm {warm_count}"
        );
        assert!(warm_count > MATCH_COUNT, "warm {warm_count}");
    }

    // 상황이 계속 바뀌어도 스스로 보내는 것은 한 판에 4회를 넘지 않는다. 제한이 실제로 걸리는지
    // 보려고 4회를 채운 판이 있었다는 것도 같이 확인한다.
    #[test]
    fn sends_at_most_four_situational_emotes_in_one_match() {
        let mut random = JavaRandom::new(4242);
        let mut busiest = 0;

        for _ in 0..MATCH_COUNT {
            let sent = run_match(BotTemperament::Smug, &mut random, SWINGING, &[]);
            assert!(sent.len() <= SITUATIONAL_MATCH_BUDGET as usize);
            busiest = busiest.max(sent.len());
        }

        assert_eq!(busiest, SITUATIONAL_MATCH_BUDGET as usize);
    }

    // 답장까지 더해도 한 판 총합은 6회다.
    #[test]
    fn sends_at_most_six_emotes_in_one_match_with_replies_included() {
        let mut random = JavaRandom::new(606);
        let chatty = [
            Incoming {
                at_millis: 10_000,
                emote: Emote::Greet,
            },
            Incoming {
                at_millis: 30_000,
                emote: Emote::Laugh,
            },
            Incoming {
                at_millis: 60_000,
                emote: Emote::Taunt,
            },
            Incoming {
                at_millis: 120_000,
                emote: Emote::Cry,
            },
            Incoming {
                at_millis: 200_000,
                emote: Emote::Surprised,
            },
        ];

        for _ in 0..MATCH_COUNT {
            let sent = run_match(BotTemperament::Smug, &mut random, SWINGING, &chatty);
            assert!(sent.len() <= MATCH_BUDGET as usize);
        }
    }

    // 사람이 겪는 3초 cooldown 과 별개로, 봇의 두 emote 사이는 최소 20초다.
    #[test]
    fn keeps_at_least_twenty_seconds_between_emotes() {
        let mut random = JavaRandom::new(7);

        for temperament in BotTemperament::ALL {
            for _ in 0..MATCH_COUNT {
                let sent = run_match(temperament, &mut random, SWINGING, &[]);
                for pair in sent.windows(2) {
                    assert!(pair[1].at_millis - pair[0].at_millis >= MIN_GAP_MILLIS);
                }
            }
        }
    }

    // WARM 은 어떤 상황에서도 약 올리지 않는다.
    #[test]
    fn warm_never_taunts() {
        let mut random = JavaRandom::new(11);

        for health in [EVEN, AHEAD, BEHIND, SWINGING] {
            for _ in 0..MATCH_COUNT {
                let sent = run_match(BotTemperament::Warm, &mut random, health, &[]);
                assert!(sent.iter().all(|one| one.emote != Emote::Taunt));
            }
        }
    }

    // 앞설 때와 밀릴 때 고르는 집합이 다르다. 인사는 20초 안에 끝나므로 그 뒤의 것만 본다.
    #[test]
    fn ahead_and_behind_draw_from_their_own_sets() {
        let mut random = JavaRandom::new(99);

        for _ in 0..MATCH_COUNT {
            let ahead = situational(&run_match(BotTemperament::Smug, &mut random, AHEAD, &[]));
            assert!(
                ahead
                    .iter()
                    .all(|one| [Emote::Taunt, Emote::Laugh].contains(&one.emote))
            );
            let behind = situational(&run_match(BotTemperament::Timid, &mut random, BEHIND, &[]));
            assert!(
                behind
                    .iter()
                    .all(|one| [Emote::Cry, Emote::Surprised].contains(&one.emote))
            );
        }
    }

    // 한 상황이 오래 이어져도 그 상황의 몫은 두 번이다. 판 내내 앞선 봇은 인사까지 합쳐 세
    // 번을 넘지 않는다.
    #[test]
    fn spends_a_separate_budget_per_situation() {
        let mut random = JavaRandom::new(1234);

        for _ in 0..MATCH_COUNT {
            let ahead = situational(&run_match(BotTemperament::Smug, &mut random, AHEAD, &[]));
            assert!(ahead.len() <= SITUATION_BUDGET as usize);
        }
    }

    // 체력이 팽팽하면 인사 말고는 하지 않는다.
    #[test]
    fn stays_quiet_while_the_score_is_close() {
        let mut random = JavaRandom::new(55);

        for _ in 0..MATCH_COUNT {
            assert!(
                situational(&run_match(BotTemperament::Smug, &mut random, EVEN, &[])).is_empty()
            );
        }
    }

    // 인사 시각이 판마다 다르다. 늘 같은 초에 오면 기계로 보인다.
    #[test]
    fn varies_the_greeting_time() {
        let mut random = JavaRandom::new(2026);
        let mut greeting_times = Vec::new();

        for _ in 0..MATCH_COUNT {
            let sent = run_match(BotTemperament::Warm, &mut random, EVEN, &[]);
            if let Some(first) = sent.first() {
                greeting_times.push(first.at_millis);
            }
        }

        assert!(!greeting_times.is_empty());
        let mut distinct = greeting_times.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(distinct.len() > 10);
        for at_millis in greeting_times {
            assert!(
                (GREETING_MIN_DELAY_MILLIS
                    ..=GREETING_MIN_DELAY_MILLIS + GREETING_DELAY_SPREAD_MILLIS + TICK_MILLIS)
                    .contains(&at_millis)
            );
        }
    }

    // 인사를 건네면 WARM 은 거의 늘 인사로 받고, STOIC 은 가끔만 받는다.
    #[test]
    fn warm_greets_back_far_more_often_than_stoic() {
        let warm_greet_backs = greet_backs(BotTemperament::Warm);
        let stoic_greet_backs = greet_backs(BotTemperament::Stoic);

        assert!(stoic_greet_backs < warm_greet_backs / 3);
        assert!(warm_greet_backs > MATCH_COUNT / 2);
    }

    // 답장에서도 WARM 은 약 올리지 않는다. 약 올림을 받아도 웃어넘긴다.
    #[test]
    fn warm_never_taunts_in_reply() {
        let mut random = JavaRandom::new(808);

        for incoming in EMOTES {
            for _ in 0..MATCH_COUNT {
                let sent = run_match(
                    BotTemperament::Warm,
                    &mut random,
                    EVEN,
                    &[Incoming {
                        at_millis: 12_000,
                        emote: incoming,
                    }],
                );
                assert!(sent.iter().all(|one| one.emote != Emote::Taunt));
            }
        }
    }

    // 답장은 한 판에 두 번까지다. 사람이 다섯 번 걸어와도 두 번만 받는다.
    #[test]
    fn sends_at_most_two_replies_in_one_match() {
        let mut random = JavaRandom::new(212);
        let spaced_out = [
            Incoming {
                at_millis: 10_000,
                emote: Emote::Greet,
            },
            Incoming {
                at_millis: 30_000,
                emote: Emote::Laugh,
            },
            Incoming {
                at_millis: 50_000,
                emote: Emote::Taunt,
            },
            Incoming {
                at_millis: 70_000,
                emote: Emote::Cry,
            },
            Incoming {
                at_millis: 90_000,
                emote: Emote::Surprised,
            },
        ];
        let mut busiest = 0;

        for _ in 0..MATCH_COUNT {
            let sent = run_match(BotTemperament::Warm, &mut random, EVEN, &spaced_out);
            let replies = replies(&sent);
            assert!(replies.len() <= REPLY_BUDGET as usize);
            busiest = busiest.max(replies.len());
        }

        assert_eq!(busiest, REPLY_BUDGET as usize);
    }

    // 사람이 연달아 다섯 번 보내도 8초 안에 오는 답장은 하나뿐이다.
    #[test]
    fn answers_a_burst_only_once() {
        let mut random = JavaRandom::new(313);
        let burst = [
            Incoming {
                at_millis: 10_000,
                emote: Emote::Greet,
            },
            Incoming {
                at_millis: 10_300,
                emote: Emote::Laugh,
            },
            Incoming {
                at_millis: 10_600,
                emote: Emote::Taunt,
            },
            Incoming {
                at_millis: 10_900,
                emote: Emote::Cry,
            },
            Incoming {
                at_millis: 11_200,
                emote: Emote::Surprised,
            },
        ];

        for _ in 0..MATCH_COUNT {
            let sent = run_match(BotTemperament::Warm, &mut random, EVEN, &burst);
            let within_the_gap = replies(&sent)
                .into_iter()
                .filter(|one| one.at_millis < 10_000 + REPLY_GAP_MILLIS)
                .count();
            assert!(within_the_gap <= 1);
        }
    }

    // 답장은 상황별 20초 간격 밖에 있다. 인사를 보낸 직후라 그 간격이 닫혀 있어도 답한다.
    #[test]
    fn answers_while_the_situational_gap_is_closed() {
        let mut random = JavaRandom::new(414);
        let mut answered = 0;

        for _ in 0..MATCH_COUNT {
            let sent = run_match(
                BotTemperament::Warm,
                &mut random,
                EVEN,
                &[Incoming {
                    at_millis: 12_000,
                    emote: Emote::Greet,
                }],
            );
            // 인사는 8.1초 안에 끝나므로, 20초 간격이 아직 열리지 않은 이 시각의 emote 는 답장뿐이다.
            let replies = replies(&sent);
            if let Some(first) = replies.first() {
                answered += 1;
                assert!(first.at_millis < MIN_GAP_MILLIS);
            }
        }

        assert!(answered > MATCH_COUNT * 3 / 4);
    }

    // 답장 시각도 흔들린다. 늘 같은 간격으로 오면 기계로 보인다.
    #[test]
    fn varies_the_reply_delay() {
        let mut random = JavaRandom::new(515);
        let mut delays = Vec::new();

        for _ in 0..MATCH_COUNT {
            let sent = run_match(
                BotTemperament::Warm,
                &mut random,
                EVEN,
                &[Incoming {
                    at_millis: 12_000,
                    emote: Emote::Greet,
                }],
            );
            if let Some(first) = replies(&sent).first() {
                delays.push(first.at_millis - 12_000);
            }
        }

        assert!(!delays.is_empty());
        let mut distinct = delays.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(distinct.len() > 10);
        for delay in delays {
            assert!(
                (REPLY_MIN_DELAY_MILLIS
                    ..=REPLY_MIN_DELAY_MILLIS + REPLY_DELAY_SPREAD_MILLIS + TICK_MILLIS)
                    .contains(&delay)
            );
        }
    }

    #[test]
    fn the_owned_generator_drives_the_public_entry_points() {
        let mut director =
            BotEmoteDirector::with_random(BotTemperament::Warm, Box::new(JavaRandom::new(3)));
        let mut seeded =
            BotEmoteDirector::with_random(BotTemperament::Warm, Box::new(JavaRandom::new(9)));
        let mut random = JavaRandom::new(3);

        let mut from_owned = Vec::new();
        let mut from_explicit = Vec::new();
        for tick in 0..2_000 {
            let now = tick * TICK_MILLIS;
            from_owned.push(director.next_emote(now, FULL_HP, FULL_HP));
            from_explicit.push(seeded.next_emote_with(now, FULL_HP, FULL_HP, &mut random));
        }

        // the owned generator is seed 3 and the explicit one is seed 3: the same greeting time
        // comes out of the first draw, whatever the second director's own generator holds
        assert_eq!(
            from_owned.iter().position(Option::is_some),
            from_explicit.iter().position(Option::is_some)
        );
    }

    fn greet_backs(temperament: BotTemperament) -> usize {
        let mut random = JavaRandom::new(20260923);
        let mut greet_backs = 0;

        for _ in 0..MATCH_COUNT {
            let sent = run_match(
                temperament,
                &mut random,
                EVEN,
                &[Incoming {
                    at_millis: 12_000,
                    emote: Emote::Greet,
                }],
            );
            if replies(&sent)
                .first()
                .is_some_and(|first| first.emote == Emote::Greet)
            {
                greet_backs += 1;
            }
        }
        greet_backs
    }

    fn total_emotes(temperament: BotTemperament, health: Health) -> usize {
        let mut random = JavaRandom::new(20260922);
        let mut total = 0;
        for _ in 0..MATCH_COUNT {
            total += run_match(temperament, &mut random, health, &[]).len();
        }
        total
    }

    fn run_match(
        temperament: BotTemperament,
        random: &mut JavaRandom,
        health: Health,
        incoming: &[Incoming],
    ) -> Vec<Sent> {
        let mut director = BotEmoteDirector::new(temperament);
        let mut sent = Vec::new();

        let mut now_millis = 0;
        while now_millis <= MATCH_MILLIS {
            for one in incoming {
                if one.at_millis == now_millis {
                    director.on_opponent_emote_with(Some(one.emote), now_millis, random);
                }
            }
            let hp = health(now_millis);
            if let Some(emote) = director.next_emote_with(now_millis, hp[0], hp[1], random) {
                sent.push(Sent {
                    at_millis: now_millis,
                    emote,
                });
            }
            now_millis += TICK_MILLIS;
        }
        sent
    }

    // 체력이 팽팽한 판에서 인사 창(최대 8.1초)이 지난 뒤에 나온 것은 답장뿐이다.
    fn replies(sent: &[Sent]) -> Vec<Sent> {
        sent.iter()
            .copied()
            .filter(|one| {
                one.at_millis
                    > GREETING_MIN_DELAY_MILLIS + GREETING_DELAY_SPREAD_MILLIS + TICK_MILLIS
            })
            .collect()
    }

    fn situational(sent: &[Sent]) -> Vec<Sent> {
        sent.iter()
            .copied()
            .filter(|one| one.at_millis >= MIN_GAP_MILLIS)
            .collect()
    }
}
