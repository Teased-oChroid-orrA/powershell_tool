//! One Find box for everything: what was typed decides how it is searched. A sentence is read as conditions; anything
//! else (including a typed question) is an exact search of the words and phrases. The user can pin the reading instead
//! of leaving it on Auto.

/// How the Find text is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindAs {
    Auto,
    Words,
    Sentence,
}

impl FindAs {
    /// The three readings in the order they are offered.
    pub(super) const ALL: [FindAs; 3] = [Self::Auto, Self::Words, Self::Sentence];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Words => "Words",
            Self::Sentence => "Sentence",
        }
    }

    /// What the reading does, for the hover text.
    pub(super) fn hint(self) -> &'static str {
        match self {
            Self::Auto => "a sentence is read as conditions, anything else as exact words and phrases",
            Self::Words => "always search the exact words and phrases as typed",
            Self::Sentence => "always read what you typed as a sentence of conditions",
        }
    }
}

/// What a Find text is, once Auto has looked at it (never `Auto`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Intent {
    Words,
    #[cfg_attr(not(feature = "nl-find"), allow(dead_code))]
    Sentence,
}

pub(super) fn classify(text: &str, pinned: FindAs) -> Intent {
    match pinned {
        FindAs::Words => Intent::Words,
        FindAs::Sentence => Intent::Sentence,
        FindAs::Auto => {
            #[cfg(feature = "nl-find")]
            if super::nl::looks_like_sentence(text) {
                Intent::Sentence
            } else {
                Intent::Words
            }
            #[cfg(not(feature = "nl-find"))]
            {
                let _ = text;
                Intent::Words
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_reads_a_sentence_or_words_and_a_pin_overrides() {
        assert_eq!(classify("how do I exclude a folder?", FindAs::Words), Intent::Words);
        assert_eq!(classify("torque, bolt", FindAs::Auto), Intent::Words);
        assert_eq!(classify("torque, bolt", FindAs::Sentence), Intent::Sentence);
        #[cfg(feature = "nl-find")]
        assert_eq!(classify("surfaces that were blended and filled and fair", FindAs::Auto), Intent::Sentence);
    }

    #[test]
    fn the_three_readings_are_offered_once_each_in_order() {
        assert_eq!(FindAs::ALL, [FindAs::Auto, FindAs::Words, FindAs::Sentence]);
        let labels: Vec<_> = FindAs::ALL.iter().map(|m| m.label()).collect();
        assert_eq!(labels, ["Auto", "Words", "Sentence"]);
    }
}
