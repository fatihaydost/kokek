// Lucene 9.12.0 Türkçe çözümleyici (Elasticsearch yerleşik `turkish` analizörünün kaynağı) ile toplu belirteçleme.
// Kullanım: java -cp "lucene-core-9.12.0.jar:lucene-analysis-common-9.12.0.jar" kiyas/LuceneTurkce.java <kip> <girdi.txt>
// Kipler:
//   tr           : TurkishAnalyzer (StandardTokenizer → ApostropheFilter → TurkishLowerCaseFilter → StopFilter(tr) → Snowball Türkçe)
//   tr_fold_once : aynı zincir, Snowball'dan ÖNCE ASCIIFoldingFilter
//   tr_fold_sonra: aynı zincir, Snowball'dan SONRA ASCIIFoldingFilter
// Her girdi satırı bir metin; çıktıda aynı sırada boşlukla ayrılmış terimler (satır başına bir metin).
import java.io.BufferedWriter;
import java.io.OutputStreamWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import org.apache.lucene.analysis.Analyzer;
import org.apache.lucene.analysis.StopFilter;
import org.apache.lucene.analysis.TokenStream;
import org.apache.lucene.analysis.Tokenizer;
import org.apache.lucene.analysis.miscellaneous.ASCIIFoldingFilter;
import org.apache.lucene.analysis.snowball.SnowballFilter;
import org.apache.lucene.analysis.standard.StandardTokenizer;
import org.apache.lucene.analysis.tokenattributes.CharTermAttribute;
import org.apache.lucene.analysis.tr.ApostropheFilter;
import org.apache.lucene.analysis.tr.TurkishAnalyzer;
import org.apache.lucene.analysis.tr.TurkishLowerCaseFilter;
import org.tartarus.snowball.ext.TurkishStemmer;

public class LuceneTurkce {
    static Analyzer zincir(boolean foldOnce) {
        return new Analyzer() {
            @Override
            protected TokenStreamComponents createComponents(String alan) {
                Tokenizer kaynak = new StandardTokenizer();
                TokenStream s = new ApostropheFilter(kaynak);
                s = new TurkishLowerCaseFilter(s);
                s = new StopFilter(s, TurkishAnalyzer.getDefaultStopSet());
                if (foldOnce) {
                    s = new ASCIIFoldingFilter(s);
                    s = new SnowballFilter(s, new TurkishStemmer());
                } else {
                    s = new SnowballFilter(s, new TurkishStemmer());
                    s = new ASCIIFoldingFilter(s);
                }
                return new TokenStreamComponents(kaynak, s);
            }
        };
    }

    public static void main(String[] a) throws Exception {
        Analyzer an = switch (a[0]) {
            case "tr" -> new TurkishAnalyzer();
            case "tr_fold_once" -> zincir(true);
            case "tr_fold_sonra" -> zincir(false);
            default -> throw new IllegalArgumentException("kip: tr | tr_fold_once | tr_fold_sonra");
        };
        List<String> satirlar = Files.readAllLines(Path.of(a[1]), StandardCharsets.UTF_8);
        try (BufferedWriter w = new BufferedWriter(new OutputStreamWriter(System.out, StandardCharsets.UTF_8))) {
            StringBuilder sb = new StringBuilder();
            for (String satir : satirlar) {
                sb.setLength(0);
                try (TokenStream ts = an.tokenStream("f", satir)) {
                    CharTermAttribute t = ts.addAttribute(CharTermAttribute.class);
                    ts.reset();
                    while (ts.incrementToken()) {
                        if (sb.length() > 0) sb.append(' ');
                        sb.append(t);
                    }
                    ts.end();
                }
                w.write(sb.toString());
                w.newLine();
            }
        }
    }
}
