package dev.reminote.trial;

import android.net.Uri;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Consumer;

/**
 * Google lets nobody sign in inside a web view, so the phone's browser does it: our site's desktop-signin.html asks
 * Google and posts the answer to a one-time address on this phone. The same as platform/google.rs on a computer.
 */
class SignIn {
    private static final int LIMIT = 32 * 1024;
    private final Uri site;
    /** What to ask the leave to read for; empty for a sign-in. */
    private final String scopes;
    private final Consumer<String> answer;
    private final AtomicBoolean answered = new AtomicBoolean();
    private final String state;
    private ServerSocket listener;

    SignIn(Uri site, String scopes, Consumer<String> answer) {
        this.site = site;
        this.scopes = scopes;
        this.answer = answer;
        byte[] random = new byte[24];
        new SecureRandom().nextBytes(random);
        StringBuilder hex = new StringBuilder();
        for (byte b : random) hex.append(String.format(Locale.ROOT, "%02x", b));
        state = hex.toString();
    }

    /** Begins to listen; the address to open, or null when that is not possible. */
    String page() {
        try {
            listener = new ServerSocket(0, 5, InetAddress.getByName("127.0.0.1"));
        } catch (IOException e) {
            return null;
        }
        new Thread(this::listen, "sign-in").start();
        return site + "/desktop-signin.html#port=" + listener.getLocalPort() + "&state=" + state + "&scopes=" + Uri.encode(scopes);
    }

    /** Ends it without an answer, if there was none yet. */
    void close() {
        done(null);
    }

    private void done(String token) {
        if (!answered.compareAndSet(false, true)) return;
        try {
            if (listener != null) listener.close();
        } catch (IOException e) {
            // Closed is closed.
        }
        answer.accept(token);
    }

    private void listen() {
        while (!answered.get()) {
            try (Socket s = listener.accept()) {
                s.setSoTimeout(3000);
                Uri fields = form(s.getInputStream());
                String said = fields == null ? null : fields.getQueryParameter("state");
                boolean right = said != null && MessageDigest.isEqual(said.getBytes(StandardCharsets.UTF_8), state.getBytes(StandardCharsets.UTF_8));
                reply(s, right);
                if (right) done(fields.getQueryParameter(scopes.isEmpty() ? "id_token" : "access_token"));
            } catch (IOException e) {
                // That one was not it, or it is over.
            }
        }
    }

    /** The fields of a form posted to "/", or null for anything else. */
    private static Uri form(InputStream in) throws IOException {
        ByteArrayOutputStream data = new ByteArrayOutputStream();
        byte[] part = new byte[4096];
        int head = -1, length = 0;
        while (head < 0 || data.size() < head + length) {
            int n = in.read(part);
            if (n < 0 || data.size() > 2 * LIMIT) return null;
            data.write(part, 0, n);
            if (head >= 0) continue;
            String text = new String(data.toByteArray(), StandardCharsets.ISO_8859_1);
            int end = text.indexOf("\r\n\r\n");
            if (end < 0) continue;
            head = end + 4;
            String[] lines = text.substring(0, end).toLowerCase(Locale.ROOT).split("\r\n");
            length = -1;
            for (String line : lines) if (line.startsWith("content-length:")) length = number(line.substring(15).trim());
            if (!lines[0].startsWith("post / ") || length < 0 || length > LIMIT) return null;
        }
        // Forms write a space as "+", which an address keeps.
        String body = new String(data.toByteArray(), head, length, StandardCharsets.UTF_8).replace("+", "%20");
        return Uri.parse("form:///?" + body);
    }

    private static int number(String s) {
        try {
            return Integer.parseInt(s);
        } catch (NumberFormatException e) {
            return -1;
        }
    }

    private static void reply(Socket s, boolean ok) throws IOException {
        boolean turkish = Locale.getDefault().getLanguage().equals("tr");
        String back = "intent://back#Intent;scheme=dev.reminote.trial;package=dev.reminote.trial;end";
        String text = !ok ? "Reminote" : "<a href=\"" + back + "\">" + (turkish ? "Tamam. Reminote’a dön" : "Done. Return to Reminote") + "</a>";
        String go = ok ? "<script>location.href='" + back + "'</script>" : "";
        byte[] body = ("<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Reminote</title><p style=\"font:18px system-ui;margin:20vh auto;text-align:center\">" + text + "</p>" + go).getBytes(StandardCharsets.UTF_8);
        String head = "HTTP/1.1 " + (ok ? "200 OK" : "400 Bad Request") + "\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: " + body.length + "\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
        s.getOutputStream().write(head.getBytes(StandardCharsets.US_ASCII));
        s.getOutputStream().write(body);
        s.getOutputStream().flush();
    }
}
