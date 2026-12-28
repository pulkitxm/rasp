package a;
import java.io.IOException;
import java.io.PrintWriter;
import jakarta.servlet.http.HttpServletResponse;
public class ServletWriters implements HttpServletResponse {
    public PrintWriter getWriter() throws IOException { return null; }
    void a(boolean b) throws IOException {
        PrintWriter writer = getWriter();
        writer.print(b);
    }
    void b(ServletWriters r) throws IOException {
        PrintWriter writer = r.getWriter();
        writer.print(1);
    }
    void c(HttpServletResponse r) throws IOException {
        PrintWriter writer = r.getWriter();
        writer.print(1);
    }
    void d() throws IOException {
        PrintWriter writer = this.getWriter();
        writer.print(1);
    }
}
