package k; import lombok.*;
@Data class A1 { private int a; } @Getter class A2 { private int a; } @Setter class A3 { private int a; } class A4 { @Getter private int a; @Setter private int b; @Getter @Setter private int c; private int d; } @lombok.Data class A5 { private int a; } @Value class A6 { private int a; }
