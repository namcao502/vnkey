use vnkey_core::{Action, Engine, ToneStyle};

/// Types `keys` into a fresh engine and returns the text an editor would show.
fn type_with(style: ToneStyle, keys: &str) -> String {
    let mut engine = Engine::new(style);
    let mut screen: Vec<char> = Vec::new();
    for key in keys.chars() {
        match engine.process_key(key) {
            Action::PassThrough => screen.push(key),
            Action::Replace { backspaces, text } => {
                assert!(backspaces <= screen.len(), "too many backspaces for {keys:?}");
                screen.truncate(screen.len() - backspaces);
                screen.extend(text.chars());
            }
        }
    }
    screen.into_iter().collect()
}

fn telex(keys: &str) -> String {
    type_with(ToneStyle::Old, keys)
}

#[test]
fn tones_on_single_vowel() {
    assert_eq!(telex("as af ar ax aj"), "á à ả ã ạ");
    assert_eq!(telex("baj"), "bạ");
}

#[test]
fn shape_keys() {
    assert_eq!(telex("aa aw ee oo ow uw dd"), "â ă ê ô ơ ư đ");
    assert_eq!(telex("DDAA"), "ĐÂ");
}

#[test]
fn full_words() {
    assert_eq!(telex("tieengs vieetj"), "tiếng việt");
    assert_eq!(telex("nguwowif"), "người");
    assert_eq!(telex("dduwowngf"), "đường");
    assert_eq!(telex("Vieejt Nam"), "Việt Nam");
}

#[test]
fn modifiers_can_be_typed_at_end_of_word() {
    assert_eq!(telex("vietej"), "việt");
    assert_eq!(telex("nguoiwf"), "người");
    assert_eq!(telex("duongwd"), "đương");
    assert_eq!(telex("toans"), "toán");
}

#[test]
fn tone_moves_when_word_grows() {
    assert_eq!(telex("hoaf"), "hòa");
    assert_eq!(telex("hoafn"), "hoàn");
}

#[test]
fn tone_style_new_puts_mark_on_second_vowel() {
    assert_eq!(type_with(ToneStyle::New, "hoaf"), "hoà");
    assert_eq!(type_with(ToneStyle::New, "thuyr"), "thuỷ");
}

#[test]
fn qu_and_gi_initials() {
    assert_eq!(telex("quas"), "quá");
    assert_eq!(telex("giaf"), "già");
    assert_eq!(telex("gif"), "gì");
    assert_eq!(telex("quaawn"), "quăn");
}

#[test]
fn w_picks_valid_target() {
    assert_eq!(telex("muaw"), "mưa");
    assert_eq!(telex("hoawngf"), "hoằng");
    assert_eq!(telex("huuw"), "hưu");
}

#[test]
fn double_key_undoes() {
    // The doubled key types one letter; a word left without marks is not restored (UniKey).
    assert_eq!(telex("ass"), "as");
    assert_eq!(telex("aaa"), "aa");
    assert_eq!(telex("aww"), "aw");
    assert_eq!(telex("mapss"), "maps");
    assert_eq!(telex("mapss "), "maps ");
    // Still Vietnamese after the undo, or no vowel: the undo stands.
    assert_eq!(telex("booong"), "boong");
    assert_eq!(telex("ddd"), "dd");
}

#[test]
fn z_removes_tone_and_tone_can_change() {
    assert_eq!(telex("asz"), "a");
    assert_eq!(telex("asf"), "à");
}

#[test]
fn stop_finals_reject_some_tones() {
    assert_eq!(telex("matj"), "mạt");
    assert_eq!(telex("matf"), "matf");
}

#[test]
fn english_words_are_left_alone() {
    assert_eq!(telex("class"), "class");
    assert_eq!(telex("string"), "string");
    assert_eq!(telex("english"), "english");
}

#[test]
fn w_and_brackets_type_themselves_outside_a_vowel() {
    assert_eq!(telex("w"), "w");
    assert_eq!(telex("ww w"), "ww w");
    assert_eq!(telex("with"), "with");
    assert_eq!(telex("a[0] [x]"), "a[0] [x]");
    assert_eq!(telex("tw"), "tw");
}

#[test]
fn non_letters_end_the_word() {
    assert_eq!(telex("as.as"), "á.á");
    assert_eq!(telex("a1s"), "a1s");
}

#[test]
fn backspace_edits_the_current_word() {
    let mut engine = Engine::new(ToneStyle::Old);
    for key in "tan".chars() {
        engine.process_key(key);
    }
    engine.backspace();
    // Word is now "ta"; a tone key should still compose on it.
    assert_eq!(
        engine.process_key('s'),
        Action::Replace { backspaces: 1, text: "á".to_string() }
    );
}

#[test]
fn tone_style_can_change_while_running() {
    let mut engine = Engine::new(ToneStyle::Old);
    engine.set_tone_style(ToneStyle::New);
    for key in "hoa".chars() {
        engine.process_key(key);
    }
    assert_eq!(engine.process_key('f'), Action::Replace { backspaces: 1, text: "à".to_string() });
}

#[test]
fn invalid_words_restore_the_typed_keys() {
    assert_eq!(telex("analysis"), "analysis");
    assert_eq!(telex("awesome"), "awesome");
    assert_eq!(telex("case"), "case");
    // A doubled tone letter is one literal letter ("ff" = "f"); type it three times for two.
    assert_eq!(telex("cofffee"), "coffee");
    assert_eq!(telex("errror"), "error");
    assert_eq!(telex("Analysis"), "Analysis");
}

#[test]
fn valid_vietnamese_is_not_restored() {
    assert_eq!(telex("khuyeens"), "khuyến");
    assert_eq!(telex("nguoiwf"), "người");
    assert_eq!(telex("huouw"), "hươu");
    assert_eq!(telex("khuya"), "khuya");
    assert_eq!(telex("ngoaif"), "ngoài");
    assert_eq!(telex("giuwx"), "giữ");
    assert_eq!(telex("quyeenf"), "quyền");
}

#[test]
fn abbreviations_without_vowels_keep_dd() {
    // Chat shorthand like "dc" for "duoc": no vowel, so the stroke stays.
    assert_eq!(telex("ddc"), "đc");
    assert_eq!(telex("ddk"), "đk");
}

#[test]
fn no_restore_after_backspace() {
    // The typed keys no longer match the word once part of it is deleted.
    let mut engine = Engine::new(ToneStyle::Old);
    for key in "aan".chars() {
        engine.process_key(key);
    }
    engine.backspace();
    assert_eq!(engine.process_key('l'), Action::PassThrough);
}

/// Like `telex`, but '<' is a Backspace.
fn telex_with_backspace(keys: &str) -> String {
    let mut engine = Engine::new(ToneStyle::Old);
    let mut screen: Vec<char> = Vec::new();
    for key in keys.chars() {
        if key == '<' {
            engine.backspace();
            screen.pop();
            continue;
        }
        match engine.process_key(key) {
            Action::PassThrough => screen.push(key),
            Action::Replace { backspaces, text } => {
                screen.truncate(screen.len() - backspaces);
                screen.extend(text.chars());
            }
        }
    }
    screen.into_iter().collect()
}

#[test]
fn backspace_over_a_separator_resumes_the_previous_word() {
    assert_eq!(telex_with_backspace("this <f"), "thì");
    assert_eq!(telex_with_backspace("vieet.<j"), "việt");
    assert_eq!(telex_with_backspace("tieeng  <<s"), "tiếng");
    // Only the last word is remembered.
    assert_eq!(telex_with_backspace("a b <s"), "a bs");
    // Not all separators deleted yet: the next key starts a new word.
    assert_eq!(telex_with_backspace("as  <s"), "á s");
}

#[test]
fn reset_forgets_the_previous_word() {
    let mut engine = Engine::new(ToneStyle::Old);
    for key in "this ".chars() {
        engine.process_key(key);
    }
    // A click or an arrow key: the caret may be anywhere now.
    engine.reset();
    engine.backspace();
    assert_eq!(engine.process_key('f'), Action::PassThrough);
}

#[test]
fn shaped_vowels_must_form_a_vietnamese_cluster() {
    // "êo" can never become Vietnamese: restored while typing.
    assert_eq!(telex("before"), "before");
    assert_eq!(telex("awe"), "awe");
}

#[test]
fn incomplete_words_are_restored_at_the_word_end() {
    // "ue" may still become "uê" while typing; at the space it is final and invalid.
    assert_eq!(telex("user "), "user ");
    assert_eq!(telex("tie."), "tie.");
    assert_eq!(telex("tueej "), "tuệ ");
    assert_eq!(telex("ddieeuf "), "điều ");
    // Real Vietnamese syllables stay, even when the English word was meant.
    assert_eq!(telex("test "), "tét ");
}

#[test]
fn finals_follow_the_vowel_cluster() {
    // "iê" needs a final; "ai" takes none.
    assert_eq!(telex("ddiee "), "ddiee ");
    assert_eq!(telex("again"), "again");
    assert_eq!(telex("awn "), "ăn ");
}

#[test]
fn open_uo_becomes_u_horn_o_at_the_word_end() {
    assert_eq!(telex("thuowr "), "thuở ");
    assert_eq!(telex("huow."), "huơ.");
    // With a final or another vowel, "ươ" stays.
    assert_eq!(telex("nguwowif "), "người ");
    assert_eq!(telex("tuowng "), "tương ");
}

#[test]
fn tone_must_fit_a_stop_final_at_the_word_end() {
    // The tilde came before the final: "tẽt" is not Vietnamese.
    assert_eq!(telex("text "), "text ");
    assert_eq!(telex("tesst "), "test ");
    // Acute and dot fit c, ch, p, t.
    assert_eq!(telex("test "), "tét ");
    assert_eq!(telex("hojc "), "học ");
}

#[test]
fn ing_with_a_tone_is_not_vietnamese() {
    assert_eq!(telex("things "), "things ");
    assert_eq!(telex("kings "), "kings ");
    assert_eq!(telex("tinhs "), "tính ");
    assert_eq!(telex("kinhs "), "kính ");
}

#[test]
fn restore_keys_puts_the_typed_keys_back() {
    let mut engine = Engine::new(ToneStyle::Old);
    for key in "mix".chars() {
        engine.process_key(key);
    }
    // Screen shows "mĩ"; Esc brings back "mix".
    assert_eq!(engine.restore_keys(), Action::Replace { backspaces: 1, text: "ix".to_string() });
    // Nothing left to restore: Esc goes through.
    assert_eq!(engine.restore_keys(), Action::PassThrough);
}

#[test]
fn restore_keys_does_nothing_for_plain_words() {
    let mut engine = Engine::new(ToneStyle::Old);
    for key in "hello".chars() {
        engine.process_key(key);
    }
    assert_eq!(engine.restore_keys(), Action::PassThrough);
}

// ---- Behaviour matched against UniKey's engine (Simple Telex, spell check, restore on) ----

#[test]
fn u_horn_then_o_becomes_uo_horn_like_unikey() {
    // One w after u is enough: "ưo" followed by more letters is "ươ".
    assert_eq!(telex("nguwoif "), "người ");
    assert_eq!(telex("dduwocj "), "được ");
    assert_eq!(telex("tuwong "), "tương ");
    assert_eq!(telex("suwonf "), "sườn ");
    // The full form still works.
    assert_eq!(telex("nguwowif "), "người ");
    assert_eq!(telex("dduwowcj "), "được ");
}

#[test]
fn circumflex_only_when_the_word_stays_vietnamese() {
    // "oe" + o: "ôe" is not Vietnamese, so the o is a letter ("oeo").
    assert_eq!(telex("ngoeof "), "ngoèo ");
    assert_eq!(telex("khoeor "), "khoẻo ");
    assert_eq!(telex("tooi "), "tôi ");
}

#[test]
fn restore_brings_back_every_key_while_the_word_has_a_mark() {
    // Like UniKey: the undo key stays in the typed keys; a word still carrying a mark is
    // restored in full, one without marks is left as it is.
    assert_eq!(telex("necessary "), "necessary ");
    assert_eq!(telex("reference "), "reference ");
    assert_eq!(telex("tomorrow "), "tomorrow ");
    assert_eq!(telex("mapss "), "maps ");
    assert_eq!(telex("off "), "of ");
}

#[test]
fn g_i_with_a_stop_final_is_not_vietnamese_like_unikey() {
    // "git", "gich", "gip" do not exist, so "gìt" is restored and s stays a letter.
    assert_eq!(telex("gifts "), "gifts ");
    assert_eq!(telex("ginf "), "gìn ");
    // A tone that does not fit the final can still change: UniKey gives "át" too.
    assert_eq!(telex("arts "), "át ");
}

#[test]
fn vowel_and_final_must_pair_like_unikey() {
    // ê takes nh, not ng; oe takes only n and t.
    assert_eq!(telex("keeng "), "keeng ");
    assert_eq!(telex("tenge "), "tenge ");
    assert_eq!(telex("poems "), "poems ");
    assert_eq!(telex("beenh "), "bênh ");
    assert_eq!(telex("khoer "), "khỏe ");
    // Exceptions UniKey allows: gi + ê + ng, qu + y + n/nh.
    assert_eq!(telex("gieengs "), "giếng ");
    assert_eq!(telex("quynh "), "quynh ");
}

#[test]
fn k_goes_only_with_e_i_y_like_unikey() {
    assert_eq!(telex("kaan "), "kaan ");
    assert_eq!(telex("karma "), "karma ");
    assert_eq!(telex("kansas "), "kansas ");
    assert_eq!(telex("kes "), "ké ");
    assert_eq!(telex("kieenf "), "kiền ");
    assert_eq!(telex("kyx "), "kỹ ");
}

#[test]
fn unikey_quirks_vnkey_keeps_better() {
    // UniKey turns any d...d into đ ("đoge"); VnKey keeps English intact.
    assert_eq!(telex("dodge "), "dodge ");
    assert_eq!(telex("dedicated "), "dedicated ");
    assert_eq!(telex("zoom "), "zoom ");
}
