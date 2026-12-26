pub(super) const LANGUAGES: &str = "aa ab ae af ak am an ar as av ay az ba be bg bh bi bm bn bo br bs ca ce ch co cr cs cu cv cy da de dv dz ee el en eo es et eu fa ff fi fj fo fr fy ga gd gl gn gu gv ha he hi ho hr ht hu hy hz ia id ie ig ii ik io is it iu ja jv ka kg ki kj kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo lt lu lv mg mh mi mk ml mn mr ms mt my na nb nd ne ng nl nn no nr nv ny oc oj om or os pa pi pl ps pt qu rm rn ro ru rw sa sc sd se sg si sk sl sm sn so sq sr ss st su sv sw ta te tg th ti tk tl tn to tr ts tt tw ty ug uk ur uz ve vi vo wa wo xh yi yo za zh zu";

pub(super) const COMMON_WORDS: [(&str, &[&str]); 7] = [
    (
        "de",
        &[
            "auf", "das", "der", "die", "ein", "eine", "für", "ist", "mit", "nicht", "und", "wir",
            "zu",
        ],
    ),
    (
        "en",
        &[
            "and", "are", "for", "from", "is", "of", "that", "the", "this", "to", "with", "you",
            "your",
        ],
    ),
    (
        "es",
        &[
            "con", "del", "el", "en", "es", "las", "los", "para", "por", "que", "su", "una", "y",
        ],
    ),
    (
        "fr",
        &[
            "avec", "dans", "des", "du", "est", "et", "la", "les", "nous", "pour", "sur", "une",
            "vous",
        ],
    ),
    (
        "it",
        &[
            "che", "con", "del", "della", "di", "gli", "il", "nel", "non", "per", "sono", "una",
            "è",
        ],
    ),
    (
        "nl",
        &[
            "dat", "de", "een", "en", "het", "met", "niet", "op", "te", "van", "voor", "wij",
            "zijn",
        ],
    ),
    (
        "pt",
        &[
            "com", "da", "do", "dos", "em", "mais", "não", "os", "ou", "para", "que", "uma", "você",
        ],
    ),
];
