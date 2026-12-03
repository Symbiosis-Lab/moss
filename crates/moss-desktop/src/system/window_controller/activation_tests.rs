use super::*;

    #[test]
    fn policy_for_exhaustive_table() {
        use DesiredPolicy::*;
        // Regular iff main-visible-with-content ∨ launcher-visible ∨ detached.
        let cases = [
            (false, false, false, Accessory),
            (true,  false, false, Regular),
            (false, true,  false, Regular),
            (false, false, true,  Regular),
            (true,  true,  false, Regular),
            (true,  false, true,  Regular),
            (false, true,  true,  Regular),
            (true,  true,  true,  Regular),
        ];
        for (m, l, d, want) in cases {
            assert_eq!(policy_for(m, l, d), want, "main={m} launcher={l} detached={d}");
        }
    }

    #[test]
    fn settle_left_waits_only_for_what_remains_after_a_real_change() {
        let now = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(settle_left(None, now), Duration::ZERO, "never changed");
        assert_eq!(settle_left(Some(now), now), ms(ACTIVATION_POLICY_DELAY_MS), "changed just now");
        assert_eq!(settle_left(Some(now - ms(30)), now), ms(ACTIVATION_POLICY_DELAY_MS - 30));
        assert_eq!(settle_left(Some(now - ms(200)), now), Duration::ZERO, "settled long ago");
    }
