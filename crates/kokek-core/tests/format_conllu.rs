#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::Path;

use kokek_core::format::{
    ConlluEmptyNode, ConlluFeats, ConlluMwtSpan, ConlluSentence, ConlluToken, MwtSplitMode,
    OflazerDialect, OutputFormat,
};
use kokek_core::{Analysis, Analyzer, MorphemeId, Pos, UposTag};

fn find_parse(analyzer: &Analyzer, word: &str, pred: impl Fn(&Analysis) -> bool) -> Analysis {
    analyzer
        .analyze(word)
        .into_iter()
        .find(pred)
        .unwrap_or_else(|| panic!("no matching parse for {word:?}"))
}

#[test]
fn oflazer_four_dialects_match_zemberek_spec() {
    let a = Analyzer::new();

    // 1. kitaplarımızdan
    let kitaplarimizdan = find_parse(&a, "kitaplarımızdan", |p| {
        p.root == "kitap" && p.pos == Pos::Noun
    });
    assert_eq!(
        kitaplarimizdan.format_as("kitaplarımızdan", OutputFormat::ZemberekDefault),
        "[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl"
    );
    assert_eq!(
        kitaplarimizdan.format_as(
            "kitaplarımızdan",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "kitap+Noun+A3pl+P1pl+Abl"
    );
    assert_eq!(
        kitaplarimizdan.format_as(
            "kitaplarımızdan",
            OutputFormat::Oflazer(OflazerDialect::Oflazer94)
        ),
        "kitap+Noun+A3pl+P1pl+Abl"
    );
    assert_eq!(
        kitaplarimizdan.format_as(
            "kitaplarımızdan",
            OutputFormat::Oflazer(OflazerDialect::Sak2008)
        ),
        "kitap+Noun+A3pl+P1pl+Abl"
    );
    assert_eq!(
        kitaplarimizdan.format_as(
            "kitaplarımızdan",
            OutputFormat::Oflazer(OflazerDialect::StarlangUpper)
        ),
        "kitap+NOUN+A3PL+P1PL+ABL"
    );

    // 2. evdeki
    let evdeki = find_parse(&a, "evdeki", |p| {
        p.root == "ev" && p.morphemes.iter().any(|m| m.id == MorphemeId::Rel)
    });
    assert_eq!(
        evdeki.format_as("evdeki", OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "ev+Noun+A3sg+Pnon+Loc^DB+Adj+Rel"
    );
    assert_eq!(
        evdeki.format_as("evdeki", OutputFormat::Oflazer(OflazerDialect::Oflazer94)),
        "ev+Noun+A3sg+Pnon+Loc^DB+Adj+Rel"
    );
    assert_eq!(
        evdeki.format_as("evdeki", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "ev+Noun+A3sg+Pnon+Loc^DB+Adj+Rel"
    );
    assert_eq!(
        evdeki.format_as(
            "evdeki",
            OutputFormat::Oflazer(OflazerDialect::StarlangUpper)
        ),
        "ev+NOUN+A3SG+PNON+LOC^DB+ADJ+REL"
    );

    // 3. gelmeyecekmiş (compound tense: split in METU/Oflazer94 vs flat in Sak/Starlang)
    let gelmeyecekmis = find_parse(&a, "gelmeyecekmiş", |p| {
        p.root == "gel"
            && p.pos == Pos::Verb
            && p.morphemes.iter().any(|m| m.id == MorphemeId::Fut)
            && p.morphemes.iter().any(|m| m.id == MorphemeId::Narr)
    });
    assert_eq!(
        gelmeyecekmis.format_as(
            "gelmeyecekmiş",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "gel+Verb+Neg+Fut^DB+Verb+Zero+Narr+A3sg"
    );
    assert_eq!(
        gelmeyecekmis.format_as(
            "gelmeyecekmiş",
            OutputFormat::Oflazer(OflazerDialect::Oflazer94)
        ),
        "gel+Verb+Neg+Fut^DB+Verb+Zero+Narr+A3sg"
    );
    assert_eq!(
        gelmeyecekmis.format_as(
            "gelmeyecekmiş",
            OutputFormat::Oflazer(OflazerDialect::Sak2008)
        ),
        "gel+Verb+Neg+Fut+Narr+A3sg"
    );
    assert_eq!(
        gelmeyecekmis.format_as(
            "gelmeyecekmiş",
            OutputFormat::Oflazer(OflazerDialect::StarlangUpper)
        ),
        "gel+VERB+NEG+FUT+NARR+A3SG"
    );

    // 4. büyük (plain adjective)
    let buyuk = find_parse(&a, "büyük", |p| {
        p.root == "büyük" && p.pos == Pos::Adjective && p.morphemes.is_empty()
    });
    assert_eq!(
        buyuk.format_as("büyük", OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "büyük+Adj"
    );
    assert_eq!(
        buyuk.format_as("büyük", OutputFormat::Oflazer(OflazerDialect::Oflazer94)),
        "büyük+Adj"
    );
    assert_eq!(
        buyuk.format_as("büyük", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "büyük+Adj"
    );
    assert_eq!(
        buyuk.format_as(
            "büyük",
            OutputFormat::Oflazer(OflazerDialect::StarlangUpper)
        ),
        "büyük+ADJ"
    );

    // 5. Additional Zemberek OflazerFormatterTest goldens
    let gidiyor = find_parse(&a, "gidiyor", |p| p.root == "git" && p.pos == Pos::Verb);
    assert_eq!(
        gidiyor.format_as("gidiyor", OutputFormat::ZemberekDefault),
        "[gitmek:Verb] gid:Verb+iyor:Prog1+A3sg"
    );
    assert_eq!(
        gidiyor.format_as(
            "gidiyor",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "git+Verb+Pos+Prog1+A3sg"
    );
    assert_eq!(
        gidiyor.format_as(
            "gidiyor",
            OutputFormat::Oflazer(OflazerDialect::StarlangUpper)
        ),
        "git+VERB+POS+PROG1+A3SG"
    );

    let kitaba = find_parse(&a, "kitaba", |p| p.root == "kitap" && p.pos == Pos::Noun);
    assert_eq!(
        kitaba.format_as("kitaba", OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "kitap+Noun+A3sg+Pnon+Dat"
    );

    let agzi = find_parse(&a, "ağzı", |p| {
        p.root == "ağız" && p.morphemes.iter().any(|m| m.id == MorphemeId::P3sg)
    });
    assert_eq!(
        agzi.format_as("ağzı", OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "ağız+Noun+A3sg+P3sg+Nom"
    );

    let kitapsiz = find_parse(&a, "kitapsız", |p| {
        p.root == "kitap" && p.morphemes.iter().any(|m| m.id == MorphemeId::Without)
    });
    assert_eq!(
        kitapsiz.format_as(
            "kitapsız",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "kitap+Noun+A3sg+Pnon+Nom^DB+Adj+Without"
    );

    let kitapcik = find_parse(&a, "kitapçık", |p| {
        p.root == "kitap" && p.morphemes.iter().any(|m| m.id == MorphemeId::Dim)
    });
    assert_eq!(
        kitapcik.format_as(
            "kitapçık",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "kitap+Noun+A3sg+Pnon+Nom^DB+Noun+Dim+A3sg+Pnon+Nom"
    );

    let okut = find_parse(&a, "okut", |p| {
        p.root == "oku" && p.morphemes.iter().any(|m| m.id == MorphemeId::Caus)
    });
    assert_eq!(
        okut.format_as("okut", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "oku+Verb^DB+Verb+Caus+Pos+Imp+A2sg"
    );

    let gitmek = find_parse(&a, "gitmek", |p| {
        p.root == "git" && p.morphemes.iter().any(|m| m.id == MorphemeId::Inf1)
    });
    assert_eq!(
        gitmek.format_as("gitmek", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "git+Verb+Pos^DB+Noun+Inf1+A3sg+Pnon+Nom"
    );

    let okuyamiyorum = find_parse(&a, "okuyamıyorum", |p| {
        p.root == "oku" && p.morphemes.iter().any(|m| m.id == MorphemeId::Unable)
    });
    assert_eq!(
        okuyamiyorum.format_as(
            "okuyamıyorum",
            OutputFormat::Oflazer(OflazerDialect::Sak2008)
        ),
        "oku+Verb^DB+Verb+Able+Neg+Prog1+A1sg"
    );

    let okuyamadan = find_parse(&a, "okuyamadan", |p| {
        p.root == "oku"
            && p.morphemes
                .iter()
                .any(|m| m.id == MorphemeId::WithoutBeingAbleToHaveDoneSo)
    });
    assert_eq!(
        okuyamadan.format_as("okuyamadan", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "oku+Verb^DB+Verb+Able+Neg^DB+Adv+WithoutHavingDoneSo"
    );

    let degildir = find_parse(&a, "değildir", |p| p.root == "değil" && p.pos == Pos::Verb);
    assert_eq!(
        degildir.format_as("değildir", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "değil+Verb+Pres+Cop+A3sg"
    );

    // Proper noun & abbreviation casing across dialects
    let ankarada = find_parse(&a, "Ankara'da", |p| p.pos == Pos::ProperNoun);
    assert_eq!(
        ankarada.format_as(
            "Ankara'da",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "Ankara+Noun+Prop+A3sg+Pnon+Loc"
    );
    assert_eq!(
        ankarada.format_as("Ankara'da", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "ankara+Noun+Prop+A3sg+Pnon+Loc"
    );
    assert_eq!(
        ankarada.format_as(
            "Ankara'da",
            OutputFormat::Oflazer(OflazerDialect::StarlangUpper)
        ),
        "Ankara+NOUN+PROP+A3SG+PNON+LOC"
    );

    let tbmmde = find_parse(&a, "TBMM'de", |p| p.pos == Pos::Abbreviation);
    assert_eq!(
        tbmmde.format_as(
            "TBMM'de",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "TBMM+Noun+Prop+A3sg+Pnon+Loc"
    );

    // Pronoun secondary POS tags
    let bunu = find_parse(&a, "bunu", |p| {
        p.root == "bu" && matches!(p.pos, Pos::Pronoun(_))
    });
    assert_eq!(
        bunu.format_as("bunu", OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "bu+Pron+DemonsP+A3sg+Pnon+Acc"
    );
    let bana = find_parse(&a, "bana", |p| {
        p.root == "ben" && matches!(p.pos, Pos::Pronoun(_))
    });
    assert_eq!(
        bana.format_as("bana", OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "ben+Pron+PersP+A1sg+Pnon+Dat"
    );

    // Genitive -ki: Pron -> Noun+Rel in METU-Sabancı
    let masaninki = find_parse(&a, "masanınki", |p| {
        p.root == "masa" && p.morphemes.iter().any(|m| m.id == MorphemeId::Rel)
    });
    assert_eq!(
        masaninki.format_as(
            "masanınki",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "masa+Noun+A3sg+Pnon+Gen^DB+Noun+Rel+A3sg+Pnon+Nom"
    );

    // Substantivized participle: METU vs Sak
    let olanlar = find_parse(&a, "olanlar", |p| {
        p.root == "ol" && p.morphemes.iter().any(|m| m.id == MorphemeId::PresPart)
    });
    assert_eq!(
        olanlar.format_as(
            "olanlar",
            OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
        ),
        "ol+Verb+Pos^DB+Adj+PresPart^DB+Noun+Zero+A3pl+Pnon+Nom"
    );
    assert_eq!(
        olanlar.format_as("olanlar", OutputFormat::Oflazer(OflazerDialect::Sak2008)),
        "ol+Verb+Pos^DB+Noun+PresPart+A3pl+Pnon+Nom"
    );

    // Adverb label in Oflazer-94 vs METU-Sabancı
    let erken = find_parse(&a, "erken", |p| {
        p.pos == Pos::Adverb && p.morphemes.is_empty()
    });
    assert_eq!(
        erken.format_as("erken", OutputFormat::Oflazer(OflazerDialect::Oflazer94)),
        "erken+Adverb"
    );
    assert_eq!(
        erken.format_as("erken", OutputFormat::Oflazer(OflazerDialect::MetuSabanci)),
        "erken+Adv"
    );

    // Oflazer-94 3-participle folding: NarrPart -> PastPart, AorPart -> PresPart
    let gelmis_part = find_parse(&a, "gelmiş", |p| {
        p.root == "gel" && p.morphemes.iter().any(|m| m.id == MorphemeId::NarrPart)
    });
    assert_eq!(
        gelmis_part.format_as("gelmiş", OutputFormat::Oflazer(OflazerDialect::Oflazer94)),
        "gel+Verb+Pos^DB+Adj+PastPart"
    );
}

#[test]
fn apertium_unimorph_leipzig_match_zemberek_spec() {
    let a = Analyzer::new();

    // Apertium
    let kitaplarimizdan = find_parse(&a, "kitaplarımızdan", |p| p.root == "kitap");
    assert_eq!(
        kitaplarimizdan.format_as("kitaplarımızdan", OutputFormat::Apertium),
        "kitap<n><pl><px1pl><abl>"
    );
    let gidiyor = find_parse(&a, "gidiyor", |p| p.root == "git" && p.pos == Pos::Verb);
    assert_eq!(
        gidiyor.format_as("gidiyor", OutputFormat::Apertium),
        "git<v><prog><p3><sg>"
    );
    let ankarada = find_parse(&a, "Ankara'da", |p| p.pos == Pos::ProperNoun);
    assert_eq!(
        ankarada.format_as("Ankara'da", OutputFormat::Apertium),
        "Ankara<np><al><loc>"
    );
    let gelemediler = find_parse(&a, "gelemediler", |p| {
        p.root == "gel" && p.morphemes.iter().any(|m| m.id == MorphemeId::Unable)
    });
    assert_eq!(
        gelemediler.format_as("gelemediler", OutputFormat::Apertium),
        "gel<v><abil><neg><ifi><p3><pl>"
    );
    let bana = find_parse(&a, "bana", |p| {
        p.root == "ben" && matches!(p.pos, Pos::Pronoun(_))
    });
    assert_eq!(
        bana.format_as("bana", OutputFormat::Apertium),
        "ben<prn><pers><p1><sg><dat>"
    );
    let mi = find_parse(&a, "mı", |p| p.pos == Pos::Question);
    assert_eq!(mi.format_as("mı", OutputFormat::Apertium), "mi<qst>");

    // UniMorph
    assert_eq!(
        kitaplarimizdan.format_as("kitaplarımızdan", OutputFormat::UniMorph),
        "kitap\tkitaplarımızdan\tN;ABL;PL;PSS1P"
    );
    assert_eq!(
        gidiyor.format_as("gidiyor", OutputFormat::UniMorph),
        "gitmek\tgidiyor\tV;IND;PRS;PROG;3;SG;POS;DECL"
    );
    let gonderirim = find_parse(&a, "gönderirim", |p| {
        p.root == "gönder" && p.pos == Pos::Verb
    });
    assert_eq!(
        gonderirim.format_as("gönderirim", OutputFormat::UniMorph),
        "göndermek\tgönderirim\tV;IND;PRS;HAB;1;SG;POS;DECL"
    );
    let goturdum = find_parse(&a, "götürdüm", |p| {
        p.root == "götür" && p.pos == Pos::Verb
    });
    assert_eq!(
        goturdum.format_as("götürdüm", OutputFormat::UniMorph),
        "götürmek\tgötürdüm\tV;IND;PST;1;SG;POS;DECL"
    );
    let gormuyormussunuz = find_parse(&a, "görmüyormuşsunuz", |p| {
        p.root == "gör" && p.pos == Pos::Verb
    });
    assert_eq!(
        gormuyormussunuz.format_as("görmüyormuşsunuz", OutputFormat::UniMorph),
        "görmek\tgörmüyormuşsunuz\tV;INFR;PRS;PROG;2;PL;NEG;DECL"
    );
    let itiyordun = find_parse(&a, "itiyordun", |p| p.root == "it" && p.pos == Pos::Verb);
    assert_eq!(
        itiyordun.format_as("itiyordun", OutputFormat::UniMorph),
        "itmek\titiyordun\tV;IND;PST;PROG;2;SG;POS;DECL"
    );
    let evdeydiler = find_parse(&a, "evdeydiler", |p| {
        p.root == "ev" && p.morphemes.iter().any(|m| m.id == MorphemeId::Past)
    });
    assert_eq!(
        evdeydiler.format_as("evdeydiler", OutputFormat::UniMorph),
        "ev\tevdeydiler\tN;ARGNO3P;SG;PST"
    );
    let kitabim = find_parse(&a, "kitabım", |p| {
        p.root == "kitap" && p.morphemes.iter().any(|m| m.id == MorphemeId::P1sg)
    });
    assert_eq!(
        kitabim.format_as("kitabım", OutputFormat::UniMorph),
        "kitap\tkitabım\tN;NOM;SG;PSS1S"
    );
    let gelenler = find_parse(&a, "gelenler", |p| {
        p.root == "gel" && p.morphemes.iter().any(|m| m.id == MorphemeId::PresPart)
    });
    assert_eq!(
        gelenler.format_as("gelenler", OutputFormat::UniMorph),
        "gelmek\tgelenler\tV.PTCP;PRS;POS;NOM;PL"
    );

    // Leipzig
    assert_eq!(
        kitaplarimizdan.format_as("kitaplarımızdan", OutputFormat::Leipzig),
        "kitap-lar-ımız-dan\tkitap-PL-POSS.1PL-ABL"
    );
    let kitabimizdan = find_parse(&a, "kitabımızdan", |p| p.root == "kitap");
    assert_eq!(
        kitabimizdan.format_as("kitabımızdan", OutputFormat::Leipzig),
        "kitab-ımız-dan\tkitap-POSS.1PL-ABL"
    );
    assert_eq!(
        gidiyor.format_as("gidiyor", OutputFormat::Leipzig),
        "gid-iyor\tgit-PROG"
    );
    let okut = find_parse(&a, "okut", |p| {
        p.root == "oku" && p.morphemes.iter().any(|m| m.id == MorphemeId::Caus)
    });
    assert_eq!(
        okut.format_as("okut", OutputFormat::Leipzig),
        "oku-t\toku-CAUS.IMP.2SG"
    );

    // CoNLL-U single-analysis format + write_formatted equivalence
    assert_eq!(
        kitaplarimizdan.format_as("kitaplarımızdan", OutputFormat::Conllu(MwtSplitMode::None)),
        "kitap\tNOUN\t_\tCase=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1"
    );
    assert_eq!(
        gidiyor.format_as("gidiyor", OutputFormat::Conllu(MwtSplitMode::None)),
        "git\tVERB\t_\tAspect=Prog|Number=Sing|Person=3|Polarity=Pos|Tense=Pres"
    );
    let mut buf = String::new();
    gidiyor
        .write_formatted("gidiyor", OutputFormat::Leipzig, &mut buf)
        .unwrap();
    assert_eq!(buf, "gid-iyor\tgit-PROG");
}

#[test]
fn conllu_mwt_split_modes() {
    let a = Analyzer::new();

    // 1. evdeki: CopulaAndKi splits into evde + ki; CopulaOnly & None keep single token
    let s_both = a.to_conllu_sentences("Evdeki kitaplar.", MwtSplitMode::CopulaAndKi);
    assert_eq!(s_both.len(), 1);
    assert_eq!(s_both[0].mwt_spans.len(), 1);
    assert_eq!(s_both[0].mwt_spans[0].start, 1);
    assert_eq!(s_both[0].mwt_spans[0].end, 2);
    assert_eq!(s_both[0].mwt_spans[0].form, "Evdeki");
    assert_eq!(s_both[0].tokens[0].form, "Evde");
    assert_eq!(s_both[0].tokens[0].feats.get("Case"), Some("Loc"));
    assert_eq!(s_both[0].tokens[1].form, "ki");
    assert_eq!(s_both[0].tokens[1].lemma, "ki");
    assert_eq!(s_both[0].tokens[1].upos, UposTag::Part);

    let s_cop = a.to_conllu_sentences("Evdeki kitaplar.", MwtSplitMode::CopulaOnly);
    assert_eq!(s_cop.len(), 1);
    assert!(s_cop[0].mwt_spans.is_empty());
    assert_eq!(s_cop[0].tokens[0].form, "Evdeki");

    let s_none = a.to_conllu_sentences("Evdeki kitaplar.", MwtSplitMode::None);
    assert_eq!(s_none.len(), 1);
    assert!(s_none[0].mwt_spans.is_empty());
    assert_eq!(s_none[0].tokens[0].form, "Evdeki");

    // 2. başlıyorlarmış: split in BOTH CopulaAndKi and CopulaOnly, unsplit in None
    for mode in [MwtSplitMode::CopulaAndKi, MwtSplitMode::CopulaOnly] {
        let sents = a.to_conllu_sentences("Göreve başlıyorlarmış.", mode);
        assert_eq!(sents.len(), 1);
        let s = &sents[0];
        assert_eq!(s.mwt_spans.len(), 1);
        assert_eq!(s.mwt_spans[0].form, "başlıyorlarmış");
        assert_eq!(
            s.mwt_spans[0].misc.as_deref(),
            Some("SpaceAfter=No"),
            "MWT header before '.' must carry SpaceAfter=No"
        );
        let t1 = &s.tokens[1];
        let t2 = &s.tokens[2];
        assert_eq!(t1.form, "başlıyorlar");
        assert_eq!(t1.lemma, "başla");
        assert_eq!(t1.upos, UposTag::Verb);
        assert_eq!(t1.misc, None);
        assert_eq!(t2.form, "mış");
        assert_eq!(t2.upos, UposTag::Aux);
        assert_eq!(t2.feats.get("Evident"), Some("Nfh"));
        assert_eq!(t2.misc, None);
    }
    let s_no_mwt = a.to_conllu_sentences("Göreve başlıyorlarmış.", MwtSplitMode::None);
    assert!(s_no_mwt[0].mwt_spans.is_empty());
    assert_eq!(s_no_mwt[0].tokens.len(), 3);

    // 3. with_dependencies attachment + error on length mismatch
    let base = s_both[0].clone();
    let n = base.tokens.len();
    let heads: Vec<u32> = (0..n).map(|i| if i == 2 { 0 } else { 3 }).collect();
    let deprels: Vec<&str> = (0..n)
        .map(|i| if i == 2 { "root" } else { "dep" })
        .collect();
    let with_deps = base.clone().with_dependencies(&heads, &deprels).unwrap();
    assert_eq!(with_deps.tokens[2].head, Some(0));
    assert_eq!(with_deps.tokens[2].deprel.as_deref(), Some("root"));
    let roundtrip = ConlluSentence::parse_all(&with_deps.to_conllu()).unwrap();
    assert_eq!(roundtrip, vec![with_deps]);

    assert!(base.with_dependencies(&[0], &["root"]).is_err());

    // 4. format_conllu multi-sentence output
    let multi = a.format_conllu(
        "Evdeki kitaplar. Göreve başlıyorlarmış.",
        MwtSplitMode::default(),
    );
    let parsed_multi = ConlluSentence::parse_all(&multi).unwrap();
    assert_eq!(parsed_multi.len(), 2);

    // 5. Degenerate sentences (Review Focus #4)
    assert!(
        a.to_conllu_sentences("", MwtSplitMode::CopulaAndKi)
            .is_empty()
    );
    assert_eq!(a.format_conllu("", MwtSplitMode::CopulaAndKi), "");

    for text in ["...", "Gel.", "https://a.tr 🚀"] {
        let sents = a.to_conllu_sentences(text, MwtSplitMode::CopulaAndKi);
        assert!(!sents.is_empty(), "expected sentence for {text:?}");
        for s in &sents {
            assert!(!s.tokens.is_empty(), "expected tokens for {text:?}");
            for (idx, tok) in s.tokens.iter().enumerate() {
                assert_eq!(tok.id, (idx + 1) as u32, "non-sequential id for {text:?}");
            }
            let rt = ConlluSentence::parse_all(&s.to_conllu()).unwrap();
            assert_eq!(rt, vec![s.clone()], "round-trip failed for {text:?}");
        }
    }

    // 6. Zero-cost Turkish compatibility aliases (`kokek_core::tr`)
    let tr_mode: kokek_core::tr::MwtBolmeKipi = MwtSplitMode::CopulaAndKi;
    let tr_fmt: kokek_core::tr::CiktiBicimi =
        OutputFormat::Oflazer(kokek_core::tr::OflazerLehcesi::MetuSabanci);
    let tr_sents: Vec<kokek_core::tr::ConlluCumle> = a.to_conllu_sentences("Gel.", tr_mode);
    assert_eq!(tr_sents.len(), 1);
    assert!(matches!(
        tr_fmt,
        OutputFormat::Oflazer(OflazerDialect::MetuSabanci)
    ));
}

#[test]
fn conllu_parse_all_lossless_real_ud_treebanks() {
    // 1. ConlluFeats conversion from UdFeats + arbitrary lossless keys + canonical sorting
    let a = Analyzer::new();
    let p = find_parse(&a, "kitaplarımızdan", |x| x.root == "kitap");
    let ud_feats = p.to_ud_feats();
    let cf: ConlluFeats = ud_feats.into();
    assert_eq!(
        cf.to_string(),
        "Case=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1"
    );
    assert_eq!(cf.get("Case"), Some("Abl"));
    assert!(!cf.is_empty());

    let mut custom = ConlluFeats::parse(
        "Typo=Yes|Polite=Infm|Foreign=Yes|ExtPos=ADP|Echo=Rdp|Degree=Sup|Definite=Ind",
    )
    .unwrap();
    assert_eq!(
        custom.to_string(),
        "Definite=Ind|Degree=Sup|Echo=Rdp|ExtPos=ADP|Foreign=Yes|Polite=Infm|Typo=Yes"
    );
    custom.insert("Number[psor]", "Sing");
    custom.insert("Number", "Plur");
    assert_eq!(
        custom
            .pairs()
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>(),
        vec![
            "Definite",
            "Degree",
            "Echo",
            "ExtPos",
            "Foreign",
            "Number",
            "Number[psor]",
            "Polite",
            "Typo"
        ]
    );
    assert!(ConlluFeats::parse("_").unwrap().is_empty());
    assert!(ConlluFeats::parse("BadFeatWithoutEquals").is_err());

    // 2. Synthetic edge fixture (Review Focus #3):
    //    # newdoc id, # old_sent_id, 3-4 MWT span, 5.1 empty node, col 9 DEPS, SpaceAfter=No
    let edge_conllu = "\
# newdoc id = doc_42
# old_sent_id = mst-99
# sent_id = edge_1
# text = Ali evdeki masayı gördü.
1\tAli\tAli\tPROPN\tProp\tCase=Nom|Number=Sing|Person=3\t5\tnsubj\t5:nsubj|5.1:nsubj\t_
2\tbir\tbir\tDET\tDet\tDefinite=Ind|Degree=Sup|Echo=Rdp|ExtPos=ADP|Foreign=Yes|Polite=Infm|Typo=Yes\t3\tdet\t_\t_
3-4\tevdeki\t_\t_\t_\t_\t_\t_\t_\tSpaceAfter=No
3\tevde\tev\tNOUN\t_\tCase=Loc|Number=Sing|Person=3\t5\tobl\t_\t_
4\tki\tki\tPART\tAttr\t_\t3\tcase\t_\t_
5\tgördü\tgör\tVERB\t_\tAspect=Perf|Evident=Fh|Number=Sing|Person=3|Polarity=Pos|Tense=Past\t0\troot\t0:root\tSpaceAfter=No
5.1\t_\tol\tVERB\t_\t_\t_\t_\t5:conj\t_
6\t.\t.\tPUNCT\tStop\t_\t5\tpunct\t_\t_
";
    let parsed = ConlluSentence::parse_all(edge_conllu).unwrap();
    assert_eq!(parsed.len(), 1);
    let s = &parsed[0];
    assert_eq!(s.sent_id.as_deref(), Some("edge_1"));
    assert_eq!(s.text, "Ali evdeki masayı gördü.");
    assert_eq!(
        s.comments,
        vec!["# newdoc id = doc_42", "# old_sent_id = mst-99"]
    );
    assert_eq!(
        s.mwt_spans,
        vec![ConlluMwtSpan {
            start: 3,
            end: 4,
            form: "evdeki".into(),
            misc: Some("SpaceAfter=No".into()),
        }]
    );
    assert_eq!(s.tokens.len(), 6);
    assert_eq!(s.tokens[0].deps.as_deref(), Some("5:nsubj|5.1:nsubj"));
    assert_eq!(s.tokens[1].feats.get("Definite"), Some("Ind"));
    assert_eq!(s.tokens[1].feats.get("ExtPos"), Some("ADP"));
    assert_eq!(s.tokens[1].feats.get("Typo"), Some("Yes"));
    assert_eq!(
        s.empty_nodes,
        vec![ConlluEmptyNode {
            after_id: 5,
            sub_id: 1,
            form: "_".into(),
            lemma: "ol".into(),
            upos: Some(UposTag::Verb),
            xpos: "_".into(),
            feats: ConlluFeats::default(),
            deps: Some("5:conj".into()),
            misc: None,
        }]
    );
    assert_eq!(s.to_conllu(), edge_conllu);
    assert_eq!(ConlluSentence::parse_all(&s.to_conllu()).unwrap(), parsed);

    // 3. Malformed inputs return Err without panicking
    let bad_inputs = [
        "1\ttoo_few_cols\t_\tNOUN\n",
        "1\ta\tb\tNOUN\t_\t_\t0\troot\t_\t_\textra_col\n",
        "abc\tword\tword\tNOUN\t_\t_\t0\troot\t_\t_\n",
        "4-2\tbadspan\t_\t_\t_\t_\t_\t_\t_\t_\n",
        "1\tword\tword\tNOT_A_UPOS\t_\t_\t0\troot\t_\t_\n",
        "1\tword\tword\tNOUN\t_\tBadFeat\t0\troot\t_\t_\n",
        "1\tword\tword\tNOUN\t_\t_\tnot_a_head\troot\t_\t_\n",
    ];
    for bad in bad_inputs {
        assert!(
            ConlluSentence::parse_all(bad).is_err(),
            "expected Err for malformed CoNLL-U: {bad:?}"
        );
    }

    // 4. Lossless round-trip on real UD v2 dev treebanks when present on disk
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in [
        "BOUN-dev.conllu",
        "Kenet-dev.conllu",
        "Penn-dev.conllu",
        "IMST-dev.conllu",
    ] {
        let path = root.join("veri/ud").join(name);
        if !path.exists() {
            continue;
        }
        let raw = std::fs::read_to_string(&path).unwrap();
        let sentences = ConlluSentence::parse_all(&raw)
            .unwrap_or_else(|e| panic!("failed to parse {name}: {e}"));
        assert!(!sentences.is_empty(), "{name} parsed 0 sentences");
        for s in &sentences {
            let emitted = s.to_conllu();
            let reparsed = ConlluSentence::parse_all(&emitted)
                .unwrap_or_else(|e| panic!("failed to reparse {name} {:?}: {e}", s.sent_id));
            assert_eq!(
                reparsed.len(),
                1,
                "sentence count drift in {name} {:?}",
                s.sent_id
            );
            assert_eq!(
                &reparsed[0], s,
                "lossless round-trip mismatch in {name} {:?}",
                s.sent_id
            );
        }
    }
}

/// Collapses a `ConlluSentence` into its sequence of surface tokens, tagged with whether
/// each surface token is an MWT span (`Some((form1, form2))`) or a single token (`None`).
fn surface_units(s: &ConlluSentence) -> Vec<(String, Option<Vec<String>>)> {
    let mut out = Vec::with_capacity(s.tokens.len());
    let mut skip_until = 0u32;
    for tok in &s.tokens {
        if tok.id <= skip_until {
            continue;
        }
        if let Some(span) = s.mwt_spans.iter().find(|m| m.start == tok.id) {
            let parts: Vec<String> = s
                .tokens
                .iter()
                .filter(|t| t.id >= span.start && t.id <= span.end)
                .map(|t| t.form.clone())
                .collect();
            out.push((span.form.clone(), Some(parts)));
            skip_until = span.end;
        } else {
            out.push((tok.form.clone(), None));
        }
    }
    out
}

/// Evaluates surface-token MWT agreement and aligned-token FEATS micro-F1 on `BOUN-dev.conllu`.
#[test]
fn boun_dev_mwt_and_feats_gate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../veri/ud/BOUN-dev.conllu");
    if !path.exists() {
        return;
    }
    let raw = std::fs::read_to_string(&path).unwrap();
    let gold_sentences = ConlluSentence::parse_all(&raw).unwrap();
    let analyzer = Analyzer::new();

    let mut total_surface = 0usize;
    let mut matched_surface_mwt = 0usize;
    let mut unaligned_surface = 0usize;
    let mut mwt_tp = 0usize;
    let mut mwt_tn = 0usize;
    let mut mwt_fp = 0usize;
    let mut mwt_fn = 0usize;
    let mut mwt_both_diff_form = 0usize;
    let mut unaligned_tok = 0usize;
    let mut feat_tp = 0usize;
    let mut feat_fp = 0usize;
    let mut aligned_feat_fn = 0usize;
    let mut feat_fn = 0usize;

    for gold in &gold_sentences {
        let gold_units = surface_units(gold);
        let pred_sents = analyzer.to_conllu_sentences(&gold.text, MwtSplitMode::CopulaAndKi);
        let pred_tokens: Vec<ConlluToken> = pred_sents
            .iter()
            .flat_map(|s| s.tokens.iter().cloned())
            .collect();
        let pred_units: Vec<(String, Option<Vec<String>>)> =
            pred_sents.iter().flat_map(surface_units).collect();

        // Align surface units greedily by exact form match (separating MWT splitting from
        // gold vs. rule-based punctuation/hyphen tokenization differences).
        let mut pi = 0usize;
        for (g_form, g_mwt) in &gold_units {
            total_surface += 1;
            let mut found = None;
            for look in 0..=4 {
                if let Some((p_form, p_mwt)) = pred_units.get(pi + look)
                    && p_form == g_form
                {
                    found = Some((pi + look, p_mwt));
                    break;
                }
            }
            if let Some((idx, p_mwt)) = found {
                pi = idx + 1;
                match (g_mwt.is_some(), p_mwt.is_some()) {
                    (false, false) => {
                        mwt_tn += 1;
                        matched_surface_mwt += 1;
                    }
                    (true, true) => {
                        mwt_tp += 1;
                        if g_mwt == p_mwt {
                            matched_surface_mwt += 1;
                        } else {
                            mwt_both_diff_form += 1;
                        }
                    }
                    (false, true) => mwt_fp += 1,
                    (true, false) => mwt_fn += 1,
                }
            } else {
                unaligned_surface += 1;
            }
        }

        // Align syntactic tokens greedily by exact form match for FEATS micro-F1.
        let mut ti = 0usize;
        for g_tok in &gold.tokens {
            let mut found = None;
            for look in 0..=4 {
                if let Some(p_tok) = pred_tokens.get(ti + look)
                    && p_tok.form == g_tok.form
                {
                    found = Some((ti + look, p_tok));
                    break;
                }
            }
            let g_set: BTreeSet<(&str, &str)> = g_tok
                .feats
                .pairs()
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            if let Some((idx, p_tok)) = found {
                ti = idx + 1;
                let p_set: BTreeSet<(&str, &str)> = p_tok
                    .feats
                    .pairs()
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                let tp = g_set.intersection(&p_set).count();
                feat_tp += tp;
                feat_fp += p_set.len() - tp;
                feat_fn += g_set.len() - tp;
                aligned_feat_fn += g_set.len() - tp;
            } else {
                unaligned_tok += 1;
                feat_fn += g_set.len();
            }
        }
    }

    let aligned_surface = total_surface - unaligned_surface;
    let mwt_aligned_pct = ((mwt_tn + mwt_tp) as f64) * 100.0 / (aligned_surface as f64);
    let mwt_exact_aligned_pct = (matched_surface_mwt as f64) * 100.0 / (aligned_surface as f64);
    let mwt_raw_pct = (matched_surface_mwt as f64) * 100.0 / (total_surface as f64);
    let feats_aligned_f1 =
        (2 * feat_tp) as f64 * 100.0 / ((2 * feat_tp + feat_fp + aligned_feat_fn) as f64);
    let feats_raw_f1 = (2 * feat_tp) as f64 * 100.0 / ((2 * feat_tp + feat_fp + feat_fn) as f64);
    eprintln!(
        "BOUN-dev gate:\n  \
         surface MWT (aligned split/non-split) = {mwt_aligned_pct:.2}% ({}/{aligned_surface})\n  \
         surface MWT (aligned exact form)      = {mwt_exact_aligned_pct:.2}% ({matched_surface_mwt}/{aligned_surface})\n  \
         surface MWT (raw incl. tok diffs)     = {mwt_raw_pct:.2}% ({matched_surface_mwt}/{total_surface}, unaligned={unaligned_surface}, tn={mwt_tn}, tp={mwt_tp}, both_diff={mwt_both_diff_form}, fp={mwt_fp}, fn={mwt_fn})\n  \
         FEATS micro-F1 (aligned tokens)       = {feats_aligned_f1:.2}% (TP={feat_tp}, FP={feat_fp}, FN={aligned_feat_fn})\n  \
         FEATS micro-F1 (raw incl. unaligned)  = {feats_raw_f1:.2}% (TP={feat_tp}, FP={feat_fp}, FN={feat_fn}, unaligned_tok={unaligned_tok})",
        mwt_tn + mwt_tp
    );
    assert!(
        mwt_exact_aligned_pct >= 98.0,
        "BOUN-dev surface MWT agreement {mwt_exact_aligned_pct:.2}% < 98.0%"
    );
    assert!(
        feats_aligned_f1 >= 92.0,
        "BOUN-dev FEATS micro-F1 {feats_aligned_f1:.2}% < 92.0%"
    );
}

/// Verifies cross-consistency between `Analysis::to_ud_feats()` (the single source of truth for
/// all 16 canonical UD v2 morphological keys) and `ConlluToken.feats` / `OutputFormat::Conllu(None)`
/// across unsplit Turkish tokens spanning nominal, pronominal, numeral, verbal, participial,
/// verbal-noun, converb, and abbreviated forms.
#[test]
fn conllu_feats_cross_consistent_with_ud_feats_on_16_canonical_keys() {
    const CANONICAL_16: [&str; 16] = [
        "Abbr",
        "Aspect",
        "Case",
        "Evident",
        "Mood",
        "Number",
        "Number[psor]",
        "NumType",
        "Person",
        "Person[psor]",
        "Polarity",
        "PronType",
        "Reflex",
        "Tense",
        "VerbForm",
        "Voice",
    ];

    type AnalysisCase = (&'static str, fn(&Analysis) -> bool);
    let a = Analyzer::new();

    // 1. Exact 16-key identity cases (where UD_Turkish-BOUN has zero dialect override over UdFeats).
    let exact_cases: &[AnalysisCase] = &[
        ("kitaplarımızdan", |p| {
            p.root == "kitap" && p.pos == Pos::Noun
        }),
        ("evdekiler", |p| {
            p.root == "ev" && p.morphemes.iter().any(|m| m.id == MorphemeId::Rel)
        }),
        ("ABD'ye", |p| p.pos == Pos::Abbreviation),
        ("1923'te", |p| p.pos == Pos::Numeral),
        ("birincisi", |p| p.pos == Pos::Numeral),
        ("beş", |p| p.pos == Pos::Numeral && p.morphemes.is_empty()),
        ("ikişer", |p| p.pos == Pos::Numeral),
        ("benim", |p| {
            p.root == "ben" && p.morphemes.iter().any(|m| m.id == MorphemeId::Gen)
        }),
        ("bunu", |p| {
            p.root == "bu" && matches!(p.pos, Pos::Pronoun(_))
        }),
        ("birbirimize", |p| {
            p.root == "birbiri" && matches!(p.pos, Pos::Pronoun(_))
        }),
        ("hiçbiri", |p| {
            p.root == "hiçbiri" && matches!(p.pos, Pos::Pronoun(_))
        }),
        ("önemli", |p| {
            p.root == "önem" && p.derived_pos() == Pos::Adjective
        }),
        ("ve", |p| p.pos == Pos::Conjunction),
        ("okumaktan", |p| {
            p.root == "oku" && p.morphemes.iter().any(|m| m.id == MorphemeId::Inf1)
        }),
        ("okuyamadan", |p| {
            p.root == "oku"
                && p.morphemes
                    .iter()
                    .any(|m| m.id == MorphemeId::WithoutBeingAbleToHaveDoneSo)
        }),
        ("gelenler", |p| {
            p.root == "gel" && p.morphemes.iter().any(|m| m.id == MorphemeId::PresPart)
        }),
    ];

    for &(surface, pred) in exact_cases {
        let parse = find_parse(&a, surface, pred);
        let ud = parse.to_ud_feats();
        let line = parse.format_as(surface, OutputFormat::Conllu(MwtSplitMode::None));
        let feats_col = line.split('\t').nth(3).expect("4-col CoNLL-U output");
        let conllu_feats = ConlluFeats::parse(feats_col).expect("valid FEATS");

        for key in CANONICAL_16 {
            // Only BOUN dialect rule on Inf1/Part: `okumaktan` (Inf1) drops Number/Person.
            if surface == "okumaktan" && matches!(key, "Number" | "Person") {
                continue;
            }
            // Nominalized participle `gelenler` receives Case=Nom in CoNLL-U BOUN.
            if surface == "gelenler" && key == "Case" {
                continue;
            }
            assert_eq!(
                conllu_feats.get(key),
                ud.get(key),
                "16-key mismatch on {surface:?} key={key}: conllu={conllu_feats} vs ud={ud}"
            );
        }
    }

    // 2. Finite / past / future / reflexive cases: verify exact agreement on every key outside
    //    the explicitly documented BOUN-2.18 overlay (`VerbForm=Fin`, `Mood=Ind`, `Reflex=Yes`,
    //    `Evident=Fh` on simple `Past`, `Fut` `Aspect=Prosp -> Imp`).
    let overlay_cases: &[AnalysisCase] = &[
        ("gidiyor", |p| p.root == "git" && p.pos == Pos::Verb),
        ("temizleşti", |p| p.root == "temiz"),
        ("okutulmadı", |p| p.root == "oku"),
        ("okuyamadım", |p| p.root == "oku" && p.pos == Pos::Verb),
        ("gelecek", |p| {
            p.root == "gel" && p.morphemes.iter().any(|m| m.id == MorphemeId::Fut)
        }),
        ("gel", |p| p.root == "gel" && p.pos == Pos::Verb),
        ("gelme", |p| {
            p.root == "gel"
                && p.pos == Pos::Verb
                && p.morphemes.iter().any(|m| m.id == MorphemeId::Neg)
        }),
        ("kendim", |p| p.root == "kendi"),
    ];

    for &(surface, pred) in overlay_cases {
        let parse = find_parse(&a, surface, pred);
        let ud = parse.to_ud_feats();
        let line = parse.format_as(surface, OutputFormat::Conllu(MwtSplitMode::None));
        let feats_col = line.split('\t').nth(3).expect("4-col CoNLL-U output");
        let conllu_feats = ConlluFeats::parse(feats_col).expect("valid FEATS");

        for key in CANONICAL_16 {
            let expected = match (key, ud.get(key)) {
                ("VerbForm", Some("Fin")) => None,
                ("Mood", Some("Ind")) => None,
                ("Reflex", Some("Yes")) => None,
                ("Aspect", Some("Prosp")) => Some("Imp"),
                ("Evident", None)
                    if parse.morphemes.iter().any(|m| m.id == MorphemeId::Past)
                        && !parse.morphemes.iter().any(|m| m.id == MorphemeId::Narr) =>
                {
                    Some("Fh")
                }
                (_, v) => v,
            };
            assert_eq!(
                conllu_feats.get(key),
                expected,
                "overlay cross-consistency mismatch on {surface:?} key={key}: conllu={conllu_feats} vs ud={ud}"
            );
        }
    }

    // 3. Sentence-level unsplit `to_conllu_sentences(..., MwtSplitMode::None)` consistency check.
    let text = "Kitaplarımızdan beş tanesi ABD'ye gidiyor.";
    let sents = a.to_conllu_sentences(text, MwtSplitMode::None);
    assert_eq!(sents.len(), 1);
    let surfaces: Vec<&str> = sents[0].tokens.iter().map(|t| t.form.as_str()).collect();
    let analyses = a.disambiguate(&surfaces);
    for (tok, analysis) in sents[0].tokens.iter().zip(&analyses) {
        let Some(an) = analysis else {
            continue;
        };
        let ud = an.to_ud_feats();
        for key in [
            "Abbr",
            "Case",
            "Number[psor]",
            "NumType",
            "Person[psor]",
            "Polarity",
            "Tense",
            "Voice",
        ] {
            if let Some(ud_v) = ud.get(key) {
                assert_eq!(
                    tok.feats.get(key),
                    Some(ud_v),
                    "sentence token {:?} key={key}: conllu={} vs ud={ud}",
                    tok.form,
                    tok.feats
                );
            }
        }
    }
}

#[test]
fn uppercase_turkish_i_and_flexible_mwt_char_slicing() {
    let strict = Analyzer::new();

    // Uppercase Turkish I (1B) <-> ı (2B) and İ (2B) <-> i (1B) must slice by Unicode char count,
    // never raw UTF-8 byte lengths.
    let s1 = strict.to_conllu_sentences("BAŞLIYORLARMIŞ.", MwtSplitMode::CopulaAndKi);
    assert_eq!(s1.len(), 1);
    assert_eq!(s1[0].mwt_spans.len(), 1);
    assert_eq!(s1[0].mwt_spans[0].form, "BAŞLIYORLARMIŞ");
    assert_eq!(s1[0].tokens[0].form, "BAŞLIYORLAR");
    assert_eq!(s1[0].tokens[1].form, "MIŞ");

    let s2 = strict.to_conllu_sentences("EVDEYİM.", MwtSplitMode::CopulaAndKi);
    assert_eq!(s2.len(), 1);
    assert_eq!(s2[0].mwt_spans.len(), 1);
    assert_eq!(s2[0].mwt_spans[0].form, "EVDEYİM");
    assert_eq!(s2[0].tokens[0].form, "EVDE");
    assert_eq!(s2[0].tokens[1].form, "YİM");

    let parse_kitap = find_parse(&strict, "KİTAPLARIMIZDAN", |p| {
        p.root == "kitap" && p.pos == Pos::Noun
    });
    let zemberek_fmt = parse_kitap.format_as("KİTAPLARIMIZDAN", OutputFormat::ZemberekDefault);
    assert!(
        zemberek_fmt.contains("] KİTAP:Noun"),
        "expected stem KİTAP in ZemberekDefault, got: {zemberek_fmt}"
    );
    let leipzig_fmt = parse_kitap.format_as("KİTAPLARIMIZDAN", OutputFormat::Leipzig);
    assert!(
        leipzig_fmt.starts_with("KİTAP-"),
        "expected stem KİTAP- in Leipzig, got: {leipzig_fmt}"
    );

    // Flexible ASCII-folded MWT slicing (`basliyorlarmis` has 1B `s`/`i` vs 2B `ş`/`ı`).
    let flex = Analyzer::new().with_mode(kokek_core::AnalysisMode::Flexible);
    let s3 = flex.to_conllu_sentences("basliyorlarmis.", MwtSplitMode::CopulaAndKi);
    assert_eq!(s3.len(), 1);
    assert_eq!(s3[0].mwt_spans.len(), 1);
    assert_eq!(s3[0].mwt_spans[0].form, "basliyorlarmis");
    assert_eq!(s3[0].tokens[0].form, "basliyorlar");
    assert_eq!(s3[0].tokens[1].form, "mis");
}
