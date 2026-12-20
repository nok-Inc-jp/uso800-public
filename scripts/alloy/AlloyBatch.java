// Alloy 6 を API 経由で動かす小さな実行器（差分テスト用の開発道具。jar は ALLOY_JAR で受け取る）。
//
// 標準入力の 1 行 = 1 ファイル（タブ区切り）:
//   <als のパス> <noOverflow 0|1> <symmetry 整数> <count 0|1> <countMax>
// 標準出力の 1 行 = 1 ファイルの結果（JSON）:
//   {"file":..,"error":null|"..","commands":[{"i":0,"label":"cmd_0","check":true,"sat":true,"count":null|N,"ms":12,"error":null|".."}]}
// count=1 のときは、解を最大 countMax 個まで数える（A4Solution.next()。時相の仕様では使わない）。
// 「exec」の -y（対称性）は効かないので（receipt が常に 20 になる）、A4Options.symmetry をここで直接設定する。
import edu.mit.csail.sdg.alloy4.A4Reporter;
import edu.mit.csail.sdg.ast.Command;
import edu.mit.csail.sdg.ast.Module;
import edu.mit.csail.sdg.parser.CompUtil;
import edu.mit.csail.sdg.translator.A4Options;
import edu.mit.csail.sdg.translator.A4Solution;
import edu.mit.csail.sdg.translator.TranslateAlloyToKodkod;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;

public class AlloyBatch {
    static String q(String s) {
        if (s == null) return "null";
        StringBuilder b = new StringBuilder("\"");
        for (char c : s.toCharArray()) {
            switch (c) {
                case '"': b.append("\\\""); break;
                case '\\': b.append("\\\\"); break;
                case '\n': b.append("\\n"); break;
                case '\r': break;
                case '\t': b.append("\\t"); break;
                default: if (c < 0x20) b.append(' '); else b.append(c);
            }
        }
        return b.append('"').toString();
    }

    public static void main(String[] args) throws Exception {
        PrintStream out = new PrintStream(System.out, true, "UTF-8");
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, "UTF-8"));
        String line;
        while ((line = in.readLine()) != null) {
            if (line.isEmpty()) continue;
            String[] f = line.split("\t");
            String file = f[0];
            boolean noOverflow = f[1].equals("1");
            int symmetry = Integer.parseInt(f[2]);
            boolean count = f[3].equals("1");
            int countMax = Integer.parseInt(f[4]);
            StringBuilder sb = new StringBuilder();
            sb.append("{\"file\":").append(q(file)).append(",");
            try {
                Module world = CompUtil.parseEverything_fromFile(A4Reporter.NOP, null, file);
                sb.append("\"error\":null,\"commands\":[");
                int i = 0;
                for (Command cmd : world.getAllCommands()) {
                    if (i > 0) sb.append(",");
                    sb.append("{\"i\":").append(i).append(",\"label\":").append(q(cmd.label))
                      .append(",\"check\":").append(cmd.check);
                    try {
                        A4Options opts = new A4Options();
                        opts.symmetry = symmetry;
                        opts.noOverflow = noOverflow;
                        long t0 = System.nanoTime();
                        A4Solution ans = TranslateAlloyToKodkod.execute_command(
                            A4Reporter.NOP, world.getAllReachableSigs(), cmd, opts);
                        boolean sat = ans.satisfiable();
                        long ms = (System.nanoTime() - t0) / 1000000;
                        sb.append(",\"sat\":").append(sat).append(",\"ms\":").append(ms);
                        if (count) {
                            // 解の数: next() が返した数（count）と、見た目の違う解の数（distinct）。
                            // Alloy は Skolem 定数や内部の原子の違いで、見た目が同じ解を重複して返すことがある。
                            // 見た目は、sig・フィールドの値の文字列（skolem の行は除く）で決める。
                            int n = 0;
                            java.util.Set<String> seen = new java.util.HashSet<>();
                            while (ans.satisfiable() && n < countMax) {
                                n++;
                                StringBuilder key = new StringBuilder();
                                for (String ln : ans.toString().split("\n")) {
                                    if (ln.startsWith("skolem") || ln.startsWith("---")) continue;
                                    key.append(ln).append('\n');
                                }
                                seen.add(key.toString());
                                ans = ans.next();
                            }
                            sb.append(",\"count\":").append(n).append(",\"distinct\":").append(seen.size())
                              .append(",\"exhausted\":").append(!ans.satisfiable());
                        }
                        sb.append(",\"error\":null}");
                    } catch (Throwable t) {
                        sb.append(",\"sat\":null,\"error\":").append(q(String.valueOf(t.getMessage()))).append("}");
                    }
                    i++;
                }
                sb.append("]}");
            } catch (Throwable t) {
                sb.append("\"error\":").append(q(String.valueOf(t.getMessage()))).append(",\"commands\":[]}");
            }
            out.println(sb);
        }
    }
}
