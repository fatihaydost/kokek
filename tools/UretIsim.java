import java.nio.file.*;
import java.util.*;
import zemberek.core.turkish.PrimaryPos;
import zemberek.morphology.TurkishMorphology;
import zemberek.morphology.generator.WordGenerator;
import zemberek.morphology.lexicon.DictionaryItem;

// İsim ve sıfat türetmesi aday kelimeleri: Zemberek üreticisiyle kök × türetme zinciri × çekim kuyruğu.
// Kullanım: java UretIsim.java <kök sayısı> <tohum> <çıktı>
public class UretIsim {
  public static void main(String[] a) throws Exception {
    TurkishMorphology m = TurkishMorphology.createWithDefaults();
    WordGenerator gen = m.getWordGenerator();
    List<DictionaryItem> kokler = new ArrayList<>();
    for (DictionaryItem i : m.getLexicon().getAllItems())
      if ((i.primaryPos == PrimaryPos.Noun || i.primaryPos == PrimaryPos.Adjective) && !i.hasAnyAttribute())
        kokler.add(i);
    kokler.sort(Comparator.comparing(i -> i.id));
    Collections.shuffle(kokler, new Random(Long.parseLong(a[1])));
    List<DictionaryItem> secilen = new ArrayList<>(kokler.subList(0, Integer.parseInt(a[0])));
    // Öznitelikli birkaç kök: yumuşama, düşme, bileşik.
    for (String id : new String[] {"kitap_Noun", "burun_Noun", "zeytinyağı_Noun", "renk_Noun", "yeşil_Adj", "mavi_Adj", "güzel_Adj", "ulu_Adj", "hak_Noun", "saat_Noun"}) {
      DictionaryItem i = m.getLexicon().getItemById(id);
      if (i != null) secilen.add(i);
    }
    String[][] zincir = {
        {}, {"Dim"}, {"Ness"}, {"Agt"}, {"With"}, {"Without"}, {"JustLike"}, {"Related"},
        {"Agt", "Ness"}, {"With", "Ness"}, {"Without", "Ness"}, {"Related", "Agt"}, {"Related", "Agt", "Ness"},
        {"Dim", "Ness"}, {"JustLike", "Ness"}, {"Ness", "With"}, {"Agt", "With"}, {"With", "Ly"},
        {"Ly"}, {"AsIf"}, {"Zero", "Ness"}, {"Zero", "Agt"}, {"With", "Zero", "Agt"},
        {"Become"}, {"Acquire"}, {"With", "Become"}, {"Ness", "Become"}};
    String[][] kuyruk = {
        {}, {"A3pl"}, {"A3pl", "P1sg", "Dat"}, {"P3sg", "Loc"}, {"P2pl", "Abl"}, {"Gen"}, {"Loc", "Rel"},
        {"Zero", "A3pl"}, {"Zero", "P3sg", "Acc"}, {"Zero", "Verb", "Past", "A3pl"}, {"Past", "A1sg"},
        {"Prog1", "A3sg"}, {"Aor", "A3pl"}, {"Caus", "Past", "A3sg"}, {"Neg", "Narr", "A2sg"}};
    TreeSet<String> out = new TreeSet<>();
    for (DictionaryItem it : secilen)
      for (String[] z : zincir) for (String[] k : kuyruk) {
        List<String> seq = new ArrayList<>(Arrays.asList(z));
        seq.addAll(Arrays.asList(k));
        try {
          for (WordGenerator.Result r : gen.generate(it, seq.toArray(new String[0]))) out.add(r.surface);
        } catch (Exception e) { /* geçersiz dizi */ }
      }
    Files.write(Path.of(a[2]), out);
    System.out.println("kelime=" + out.size());
  }
}
