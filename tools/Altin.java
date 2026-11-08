import java.nio.file.*;
import java.util.*;
import zemberek.core.turkish.PrimaryPos;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;

// Kelime listesi için Zemberek'in kokek kapsamındaki bütün bölütlemelerini yazar (küme ölçümü).
// Kapsam: isim ya da zamir kökü; çekim ekleri, -ki (Rel) ve ek-fiil (sıfır → fiil: -ydI, -ymIş,
// -ysA, kişi, -DIr, +yken, -cAsInA); fiil kökünde çekim (çatı, olumsuzluk, zaman, kip, kişi);
// sıfat kökü ve isim/sıfat türetmeleri (-cIk, -lIk, -CI, -lI, -sIz, -msI, -sAl, -lAş, -lAn, -cA);
// fiilden türetme (isim-fiil, sıfat-fiil, ulaç, birleşik fiil); kapalı sınıflar (sayı, zarf, edat,
// bağlaç, ünlem, belirleyici, ikileme, soru eki). Kapsam izinli morfem listesiyle belirlenir;
// noktalama ve çalışma anında üretilen kökler (rakam, e-posta) dışarıda; kesmeli bilinmeyen
// kelimenin geçici özel isim kökü içeride.
// Çıktı: kelime \t bölütleme ;; bölütleme ...  (kapsamda çözümleme yoksa ikinci sütun boş)
public class Altin {
  static final Locale TR = Locale.forLanguageTag("tr");
  static final Set<String> IZINLI = new HashSet<>(Arrays.asList(
      "Noun", "Pron", "Adj", "Zero", "Rel",
      "Num", "Conj", "Interj", "Det", "Dup", "Postp", "Ques",
      "A1sg", "A2sg", "A3sg", "A1pl", "A2pl", "A3pl",
      "Pnon", "P1sg", "P2sg", "P3sg", "P1pl", "P2pl", "P3pl",
      "Nom", "Dat", "Acc", "Loc", "Abl", "Gen", "Ins", "Equ",
      "Verb", "Pres", "Past", "Narr", "Cond", "Cop", "While", "AsIf", "Adv",
      "Caus", "Pass", "Able", "Unable", "Neg", "Recip", "Reflex", "Imp", "Prog1", "Prog2", "Aor",
      "Fut", "Opt", "Desr", "Neces",
      "Dim", "Ness", "Agt", "With", "Without", "JustLike", "Related", "Become", "Acquire", "Ly",
      "Inf1", "Inf2", "Inf3", "ActOf", "PastPart", "FutPart", "NarrPart", "AorPart", "PresPart",
      "FeelLike", "NotState", "When", "SinceDoingSo", "ByDoingSo", "Adamantly", "AfterDoingSo",
      "WithoutBeingAbleToHaveDoneSo", "AsLongAs", "WithoutHavingDoneSo", "EverSince", "Repeat",
      "Almost", "Hastily", "Stay", "Start"));

  public static void main(String[] a) throws Exception {
    TurkishMorphology m = TurkishMorphology.createWithDefaults();
    List<String> out = new ArrayList<>();
    for (String w : Files.readAllLines(Path.of(a[0]))) {
      w = w.trim(); if (w.isEmpty()) continue;
      TreeSet<String> segs = new TreeSet<>();
      for (SingleAnalysis s : m.analyze(w)) {
        if (s.isUnknown()) continue;
        // Çalışma anı kökü yalnız kesmeli bilinmeyen kelimede (Mordasov'dakiler): özel isim tahmini.
        boolean rakam = w.matches(".*\\d.*") && s.getDictionaryItem().primaryPos == PrimaryPos.Numeral;
        if (s.isRuntime() && !rakam && !(w.indexOf('\'') > 0 && !w.matches(".*\\d.*")
            && (s.getDictionaryItem().secondaryPos == zemberek.core.turkish.SecondaryPos.ProperNoun
                || s.getDictionaryItem().secondaryPos == zemberek.core.turkish.SecondaryPos.RomanNumeral))) continue;
        PrimaryPos p = s.getDictionaryItem().primaryPos;
        if (p == PrimaryPos.Punctuation || p == PrimaryPos.Unknown) continue;
        boolean ok = true;
        for (var md : s.getMorphemeDataList()) if (!IZINLI.contains(md.morpheme.id)) { ok = false; break; }
        if (!ok) continue;
        StringBuilder sb = new StringBuilder(s.getDictionaryItem().root.toLowerCase(TR));
        var md = s.getMorphemeDataList();
        for (int i = 1; i < md.size(); i++) if (!md.get(i).surface.isEmpty()) sb.append('+').append(md.get(i).surface.toLowerCase(TR));
        segs.add(sb.toString());
      }
      out.add(w + "\t" + String.join(" ;; ", segs));
    }
    Files.write(Path.of(a[1]), out);
  }
}
