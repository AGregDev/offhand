package dev.agreg.offhand;

/** Run by build.ps1 on the PC, before the APK is made. */
final class PairingTest {
    private static final String KEY = "0123456789abcdef0123456789abcdef";

    public static void main(String[] args) {
        String want = "http://192.168.1.5:4770/#" + KEY;
        for (String good : new String[] {"offhand://192.168.1.5:4770/" + KEY, want, " " + want + "\n"}) {
            Pairing p = Pairing.read(good);
            check(p != null && p.link().equals(want) && p.origin.equals("http://192.168.1.5:4770"), good);
        }
        for (String bad : new String[] {null, "", "hello", "http://192.168.1.5:4770/", "http://192.168.1.5:4770/#" + KEY + "0",
                "http://192.168.1.5:4770/#" + KEY.toUpperCase(), "http://8.8.8.8:4770/#" + KEY, "http://172.32.0.1:4770/#" + KEY,
                "http://192.168.1.500:4770/#" + KEY, "http://192.168.1.5:0/#" + KEY, "http://192.168.1.5:70000/#" + KEY,
                "https://192.168.1.5:4770/#" + KEY, "offhand://192.168.1.5.evil.com:4770/" + KEY, "http://pc:4770/#" + KEY}) {
            check(Pairing.read(bad) == null, bad);
        }
    }

    private static void check(boolean ok, String what) {
        if (!ok) throw new AssertionError(what);
    }
}
