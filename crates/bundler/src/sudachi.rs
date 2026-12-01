//! Sudachi's parse and lookup, as owned words, with SudachiPy's configuration
//! (`resources/sudachi`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sudachi::analysis::Mode;
use sudachi::analysis::stateful_tokenizer::StatefulTokenizer;
use sudachi::config::Config;
use sudachi::dic::dictionary::JapaneseDictionary;
use sudachi::prelude::{Morpheme, MorphemeList};

use crate::Error;

/// A word of Sudachi: of a parse, of a lookup, or one that a fine cut makes up.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub surface: String,
    /// The characters of the parsed text that it covers.
    pub begin: usize,
    pub end: usize,
    pub pos: [String; 6],
    pub dictionary_form: String,
    pub normalized_form: String,
    pub reading: String,
    pub oov: bool,
    /// The parts of a word of a parse in modes B and A, if it has 2 or more.
    pub split_b: Vec<Word>,
    pub split_a: Vec<Word>,
}

impl Word {
    /// A word that no entry of Sudachi fits: a common noun, read `reading`.
    pub fn unknown(surface: &str, reading: &str, begin: usize, end: usize) -> Word {
        Word {
            surface: surface.to_owned(),
            begin,
            end,
            pos: ["名詞", "普通名詞", "一般", "*", "*", "*"].map(String::from),
            dictionary_form: surface.to_owned(),
            normalized_form: surface.to_owned(),
            reading: reading.to_owned(),
            oov: true,
            split_b: Vec::new(),
            split_a: Vec::new(),
        }
    }

    /// The parts of the word in the mode, B or A.
    pub fn split(&self, mode: Mode) -> &[Word] {
        match mode {
            Mode::B => &self.split_b,
            _ => &self.split_a,
        }
    }
}

type Dict = Arc<JapaneseDictionary>;

fn owned(m: &Morpheme<'_, Dict>) -> Word {
    let pos = m.part_of_speech();
    Word {
        surface: m.surface().to_string(),
        begin: m.begin_c(),
        end: m.end_c(),
        pos: std::array::from_fn(|i| pos.get(i).cloned().unwrap_or_else(|| "*".into())),
        dictionary_form: m.dictionary_form().to_owned(),
        normalized_form: m.normalized_form().to_owned(),
        reading: m.reading_form().to_owned(),
        oov: m.is_oov(),
        split_b: Vec::new(),
        split_a: Vec::new(),
    }
}

/// The parts of m in the mode, or none if it has fewer than 2.
fn parts(dict: &Dict, m: &Morpheme<'_, Dict>, mode: Mode) -> Result<Vec<Word>, Error> {
    let mut list = MorphemeList::empty(dict.clone());
    if !m.split_into(mode, &mut list)? || list.len() < 2 {
        return Ok(Vec::new());
    }
    Ok(list.iter().map(|x| owned(&x)).collect())
}

/// SudachiDict and its tokenizer, in mode C.
pub struct Sudachi {
    dict: Dict,
    tokenizer: StatefulTokenizer<Dict>,
}

impl Sudachi {
    /// The dictionary `system_dic`, with the configuration and resources in `resources`
    /// (sudachi.json, char.def, unk.def, rewrite.def).
    pub fn open(system_dic: &Path, resources: &Path) -> Result<Sudachi, Error> {
        let config = Config::new(
            Some(resources.join("sudachi.json")),
            Some(PathBuf::from(resources)),
            Some(PathBuf::from(system_dic)),
        )?;
        let dict = Arc::new(JapaneseDictionary::from_cfg(&config)?);
        let tokenizer = StatefulTokenizer::new(dict.clone(), Mode::C);
        Ok(Sudachi { dict, tokenizer })
    }

    /// Another tokenizer of the same dictionary, for another thread.
    pub fn fork(&self) -> Sudachi {
        Sudachi {
            dict: self.dict.clone(),
            tokenizer: StatefulTokenizer::new(self.dict.clone(), Mode::C),
        }
    }

    /// The words of the parse of `text` in mode C, each with its parts in modes B and A.
    pub fn parse(&mut self, text: &str) -> Result<Vec<Word>, Error> {
        self.tokenizer.reset().push_str(text);
        self.tokenizer.do_tokenize()?;
        let mut list = MorphemeList::empty(self.dict.clone());
        list.collect_results(&mut self.tokenizer)?;
        let mut out = Vec::with_capacity(list.len());
        for m in list.iter() {
            let mut w = owned(&m);
            w.split_b = parts(&self.dict, &m, Mode::B)?;
            w.split_a = parts(&self.dict, &m, Mode::A)?;
            out.push(w);
        }
        Ok(out)
    }

    /// The entries of the dictionary whose headword is `surface`, as SudachiPy's
    /// `Dictionary.lookup` gives them.
    pub fn lookup(&self, surface: &str) -> Result<Vec<Word>, Error> {
        let mut list = MorphemeList::empty(self.dict.clone());
        list.lookup(surface, sudachi::dic::subset::InfoSubset::all())?;
        Ok(list.iter().map(|m| owned(&m)).collect())
    }
}
