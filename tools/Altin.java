import java.nio.file.*;
import java.util.*;
import zemberek.core.turkish.PrimaryPos;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.analysis.*;

// Kelime listesi için Zemberek'in kokek kapsamındaki bütün bölütlemelerini yazar (küme ölçümü).
// Kapsam: isim ya da zamir kökü; çekim ekleri, -ki (Rel) ve ek-fiil (sıfır → fiil: -ydI, -ymIş,
// -ysA, kişi, -DIr, +yken, -cAsInA); fiil kökünde çekim (çatı, olumsuzluk, zaman, kip, kişi);
// isim-fiil, sıfat-fiil, ulaç, birleşik fiil yok.
// Çıktı: kelime \t bölütleme ;; bölütleme ...  (kapsamda çözümleme yoksa ikinci sütun boş)
public class Altin {
  static final Locale TR = Locale.forLanguageTag("tr");
  static final Set<String> IZINLI = new HashSet<>(Arrays.asList(
      "Noun", "Pron", "Adj", "Zero", "Rel",
      "A1sg", "A2sg", "A3sg", "A1pl", "A2pl", "A3pl",
      "Pnon", "P1sg", "P2sg", "P3sg", "P1pl", "P2pl", "P3pl",
      "Nom", "Dat", "Acc", "Loc", "Abl", "Gen", "Ins", "Equ",
      "Verb", "Pres", "Past", "Narr", "Cond", "Cop", "While", "AsIf", "Adv",
      "Caus", "Pass", "Able", "Unable", "Neg", "Recip", "Reflex", "Imp", "Prog1", "Prog2", "Aor",
      "Fut", "Opt", "Desr", "Neces"));
  static final Set<String> FIIL_TURETME = new HashSet<>(Arrays.asList(
      "Caus", "Pass", "Able", "Unable", "Recip", "Reflex"));

  public static void main(String[] a) throws Exception {
    TurkishMorphology m = TurkishMorphology.createWithDefaults();
    List<String> out = new ArrayList<>();
    for (String w : Files.readAllLines(Path.of(a[0]))) {
      w = w.trim(); if (w.isEmpty()) continue;
      TreeSet<String> segs = new TreeSet<>();
      for (SingleAnalysis s : m.analyze(w)) {
        if (s.isUnknown()) continue;
        PrimaryPos p = s.getDictionaryItem().primaryPos;
        if (p != PrimaryPos.Noun && p != PrimaryPos.Pronoun && p != PrimaryPos.Verb) continue;
        boolean ok = true;
        for (var md : s.getMorphemeDataList()) if (!IZINLI.contains(md.morpheme.id)) { ok = false; break; }
        // Sıfat yalnız -ki'den sonra, sıfırla isme dönebilir; zamir kökünden sıfıra geçiş (fiil) yok.
        var g = s.getGroups();
        for (int i = 1; i < g.length && ok; i++) {
          String ilk = g[i].getMorphemes().get(0).morpheme.id;
          if (ilk.equals("Rel")) continue;
          PrimaryPos once = g[i - 1].getPos(), simdi = g[i].getPos();
          if (ilk.equals("Zero") && simdi == PrimaryPos.Noun && once == PrimaryPos.Adjective) continue;
          if (ilk.equals("Zero") && simdi == PrimaryPos.Verb
              && (once == PrimaryPos.Noun || once == PrimaryPos.Pronoun || once == PrimaryPos.Adjective)) continue;
          if ((ilk.equals("While") || ilk.equals("AsIf")) && once == PrimaryPos.Verb) continue;
          if (FIIL_TURETME.contains(ilk) && once == PrimaryPos.Verb && simdi == PrimaryPos.Verb) continue;
          ok = false;
        }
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
