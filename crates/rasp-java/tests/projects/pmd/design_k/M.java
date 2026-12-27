package k; import other.Data; import lombok.*;
@Data class C1 { private int a; } @Getter class C2 { private int a; } @interface Setter {} @Setter class C3 { private int a; }
