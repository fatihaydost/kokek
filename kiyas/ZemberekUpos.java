import java.nio.file.*;
import java.util.*;
import zemberek.core.turkish.*;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;
import zemberek.morphology.lexicon.RootLexicon;

// `java -cp "veri/lib/*" kiyas/ZemberekUpos.java dosya`: satır başına tokenlar → satır başına UPOS.
// Eşleme yaklaşık (bkz. kiyas/upos_olc.py). Önbellek kapalı; JIT için girdi bir kez ısınma turunda işlenir.
public class ZemberekUpos {
  static String upos(SingleAnalysis x, String w) {
    if (w.codePoints().noneMatch(Character::isLetterOrDigit)) return "PUNCT";
    if (x.isUnknown()) return "X";
    PrimaryPos p = x.getPos();
    if (p == PrimaryPos.Noun && x.getDictionaryItem().secondaryPos == SecondaryPos.ProperNoun) return "PROPN";
    switch (p) {
      case Noun: return "NOUN";
      case Adjective: return "ADJ";
      case Adverb: return "ADV";
      case Verb: return "VERB";
      case Pronoun: return "PRON";
      case Numeral: return "NUM";
      case Determiner: return "DET";
      case PostPositive: return "ADP";
      case Conjunction: return "CCONJ";
      case Interjection: return "INTJ";
      case Question: return "AUX";
      case Punctuation: return "PUNCT";
      default: return "X";
    }
  }

  public static void main(String[] a) throws Exception {
    zemberek.core.logging.Log.setError();
    TurkishMorphology m = TurkishMorphology.builder()
        .setLexicon(RootLexicon.getDefault()).disableCache().build();
    List<String> satirlar = Files.readAllLines(Path.of(a[0]));
    StringBuilder out = null;
    long sure = 0; int n = 0;
    for (int tur = 0; tur < 2; tur++) {
      out = new StringBuilder(); n = 0;
      long t = System.nanoTime();
      for (String s : satirlar) {
        String[] toklar = s.split(" ");
        n += toklar.length;
        List<WordAnalysis> wa = new ArrayList<>();
        for (String w : toklar) wa.add(m.analyze(w));
        List<SingleAnalysis> en = m.disambiguate(s, wa).bestAnalysis();
        List<String> r = new ArrayList<>();
        for (int i = 0; i < toklar.length; i++) r.add(upos(en.get(i), toklar[i]));
        out.append(String.join(" ", r)).append('\n');
      }
      sure = System.nanoTime() - t;
    }
    System.out.print(out);
    System.err.printf(Locale.ROOT, "sure_s=%.3f kelime=%d%n", sure / 1e9, n);
  }
}
