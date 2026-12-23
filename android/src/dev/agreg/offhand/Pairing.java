package dev.agreg.offhand;

import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** A PC's address and key, as carried by the pairing link. */
final class Pairing {
    /** offhand://ip:port/key from the page's link, or http://ip:port/#key pasted from the PC. */
    private static final Pattern LINK =
            Pattern.compile("(?:offhand://|http://)(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3}):(\\d{1,5})/#?([0-9a-f]{32})");

    /** http://ip:port, without a slash at the end. */
    final String origin;
    final String key;

    private Pairing(String origin, String key) {
        this.origin = origin;
        this.key = key;
    }

    /** Null unless the text is a pairing link to a private address. */
    static Pairing read(String text) {
        if (text == null) return null;
        Matcher m = LINK.matcher(text.trim());
        if (!m.matches()) return null;
        int[] ip = new int[4];
        for (int i = 0; i < 4; i++) {
            ip[i] = Integer.parseInt(m.group(i + 1));
            if (ip[i] > 255) return null;
        }
        int port = Integer.parseInt(m.group(5));
        if (port < 1 || port > 65535 || !isPrivate(ip[0], ip[1])) return null;
        return new Pairing("http://" + ip[0] + "." + ip[1] + "." + ip[2] + "." + ip[3] + ":" + port, m.group(6));
    }

    /** The same networks the PC answers. */
    private static boolean isPrivate(int a, int b) {
        return a == 10 || a == 127 || (a == 172 && b >= 16 && b < 32) || (a == 192 && b == 168)
                || (a == 169 && b == 254) || (a == 100 && b >= 64 && b < 128);
    }

    String link() {
        return origin + "/#" + key;
    }
}
