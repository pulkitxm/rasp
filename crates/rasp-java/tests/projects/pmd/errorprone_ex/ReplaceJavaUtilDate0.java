import java.util.Date;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.ZonedDateTime;

public class Foo {
    void problematic() {
        // Problematic - using legacy Date API
        Date now = new Date();
        Date epoch = new Date(0L);
        Date custom = new Date(124, 0, 15); // Deprecated constructor: year=1900+124=2024, month=0=January
        
        // Mutable operations are error-prone
        now.setTime(System.currentTimeMillis());
    }
    
    void preferred() {
        // Preferred - using modern java.time API
        Instant now = Instant.now(); // For timestamps
        LocalDate today = LocalDate.now(); // For date only
        LocalDateTime dateTime = LocalDateTime.now(); // For date and time
        ZonedDateTime zonedDateTime = ZonedDateTime.now(); // With timezone
        
        // Immutable operations are safer
        LocalDate tomorrow = today.plusDays(1);
        LocalDateTime nextHour = dateTime.plusHours(1);
    }
}
