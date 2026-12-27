package k; import lombok.Data; import other.*;
@Data class B1 { private int a; } @Getter class B2 { private int a; } @Setter class B3 { private int a; } @other.Data class B4 { private int a; } class B5 { @lombok.Getter private int a; @lombok.Setter private int b; }
