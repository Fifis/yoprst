# Check if the declension keys of ../morphology.tsv exist in Zaliznyak's «Грамматический словарь» (2010)
# Output: notation-audit.tsv (one row per key) and notation-examples.tsv (one row per example word of a key).

# Step 1. Download the dictionary from GitHub, unpack it here, and delete the archive
download.file("https://github.com/gramdict/zalizniak-2010/archive/refs/heads/master.tar.gz", "zalizniak.tar.gz")
untar("zalizniak.tar.gz")
unlink("zalizniak.tar.gz")
folder <- "zalizniak-2010-master/dictionary"

# Step 2. Read all articles: common nouns, adjectives, and pronouns, then verbs, then proper names.
common.files <- c(list.files(file.path(folder, "Нарицательные"), full.names = TRUE),
                  list.files(file.path(folder, "Глаголы"), full.names = TRUE))
articles <- character(0)
for (file in common.files) articles <- c(articles, readLines(file, encoding = "UTF-8"))
proper.names <- readLines(file.path(folder, "Собственные.txt"), encoding = "UTF-8")
scope <- c(rep("common", length(articles)), rep("proper", length(proper.names)))
articles <- c(articles, proper.names)
articles <- gsub("_", "", articles)  # underscores only mark italics and bold

# The headword is the first word, without the homonym number («1/па́пка», «2-3/ба́ба»). For looking up example
# words, it is also written without stress marks (U+0300, U+0301), with ё as one letter, and in lower case.
headword <- sub(" .*$", "", articles)
headword <- sub("^[0-9,-]+/", "", headword)
lemma <- gsub("[\u0300\u0301]", "", headword)
lemma <- gsub("\u0435\u0308", "ё", lemma)
lemma <- tolower(lemma)

# Step 3. Find every «grammatical symbol + index» pair in the articles, e.g. «ж 1d, ё», «нсв 8b/b (-г-), ё»,
# «п <мс 1a>». An article may have several (subarticles, a paradigm in angle brackets such as «мо <жо 1a>»; plural-only
# nouns always give theirs in brackets: «волосёнки мн. <ж 3*a>»). A parallel index, «опёнок м, 3°a//3*a», stands for two
# pairs, «м 3°a» and «м 3*a»: the symbol is written out again before the search.
#   symbol: мо, жо, со, м, ж, с (nouns), ф. (surname), п (adjective), мс (pronoun), св, нсв (verb);
#           not preceded by a letter, so that the «с» of «пёс» or the «св» of «нсв» is not taken for a symbol;
#   then an optional comma and the label «нп» (intransitive verb);
#   index:  0, or a number with * or °, the stress letters (a, b/c, c'' …), and the marks ①–⑨, ⌧, ✕, ~, —, ÷, [②];
#   then the stem consonant of some verbs «(-г-)», «, ё» (е/ё alternation), and «, §9» (a section of the grammar).
symbol.pattern <- "(?<![\\p{L}\\p{M}])(мо|жо|со|м|ж|с|ф\\.|п|мс|св|нсв)"
parallel <- paste0(symbol.pattern, "(,? (?:нп )?)([^ /]+)//(?=[0-9])")
indexed <- articles
while (any(grepl(parallel, indexed, perl = TRUE))) indexed <- gsub(parallel, "\\1\\2\\3; \\1 ", indexed, perl = TRUE)

pair.pattern <- paste0(symbol.pattern, ",? (?:нп )?",
                       "(?:0|[0-9]+[*°]?[a-f]'*(?:/[a-f]'*)?(?:[①②③④⑤⑥⑦⑧⑨⌧✕~—÷]|\\[[①②③④⑤⑥⑦⑧⑨]+\\])*)",
                       "(?: \\(-[а-я]+-\\))?(?:, ё)?(?:, ?§ ?[0-9]+)?")
pairs <- regmatches(indexed, gregexpr(pair.pattern, indexed, perl = TRUE))
count <- lengths(pairs)
zaliznyak <- data.frame(article = rep(seq_along(articles), count), pair = unlist(pairs))
zaliznyak$scope <- scope[zaliznyak$article]

# Split each pair into the symbol and the index. Animacy does not change the declension type here, so мо, жо, со
# become м, ж, с; both aspects of a verb become «гл». The verb stem consonant is dropped from the index.
zaliznyak$symbol <- sub(",? .*$", "", zaliznyak$pair)
zaliznyak$symbol <- sub("^([мжс])о$", "\\1", zaliznyak$symbol)
zaliznyak$symbol[zaliznyak$symbol %in% c("св", "нсв")] <- "гл"
zaliznyak$index <- sub("^[^ ]+,? (нп )?", "", zaliznyak$pair)
zaliznyak$index <- sub(" \\(-[а-я]+-\\)", "", zaliznyak$index)

# Step 4. Read my keys. The prefix of a key tells where to look in Zaliznyak's dictionary: which file (common or
# proper names) and which symbol. Proper names are compared regardless of gender; plural-only nouns of the first
# declension with the feminine paradigm that Zaliznyak gives them; participles with adjectives, since Zaliznyak gives
# them no articles of their own and they decline like adjectives.
morphology <- readLines("../morphology.tsv", encoding = "UTF-8")
morphology <- morphology[!grepl("^#", morphology) & morphology != ""]
keys <- read.delim(text = morphology, quote = "", colClasses = "character")

prefixes <- data.frame(
  prefix = c("n_d1_f_", "n_d1_n_", "n_d1_pl_", "n_d1_p_", "n_d2_m_", "n_d2_n_", "n_d2_p_", "n_d3_f_", "n_d3_p_",
             "pn_", "adj_", "p_a_", "p_p_", "v_"),
  scope = c("common", "common", "common", "proper", "common", "common", "proper", "common", "proper",
            "common", "common", "common", "common", "common"),
  symbol = c("ж", "с", "ж", "", "м", "с", "", "ж", "", "мс", "п", "п", "п", "гл"))

# Step 5. Look up each key. For a key that is not found, list Zaliznyak's indices of the same part of speech that
# share its number and stress letters, with the number of articles, as candidates for renaming.
audit <- data.frame(key = keys$type, symbol = "", index = "", articles = NA, examples = "", similar = "")
for (i in seq_len(nrow(keys))) {
  key <- keys$type[i]
  row <- 0
  for (j in seq_len(nrow(prefixes))) if (startsWith(key, prefixes$prefix[j])) row <- j
  if (row == 0) next  # adv, aux, n_irr, n_fam_ok …: no index to compare
  index <- sub("_.*$", "", substring(key, nchar(prefixes$prefix[row]) + 1))
  if (!grepl("^[0-9]", index)) next  # adj_irr, v_irr …

  same.place <- zaliznyak$scope == prefixes$scope[row]
  if (prefixes$symbol[row] != "") same.place <- same.place & zaliznyak$symbol == prefixes$symbol[row]
  found <- unique(zaliznyak$article[same.place & zaliznyak$index == index])
  audit$symbol[i] <- prefixes$symbol[row]
  audit$index[i] <- index
  audit$articles[i] <- length(found)
  audit$examples[i] <- paste(head(unique(headword[found]), 3), collapse = ", ")

  if (length(found) == 0) {
    core <- sub("^([0-9]+[*°]?[a-f]'*(/[a-f]'*)?).*$", "\\1", index)
    nearby <- zaliznyak[same.place & startsWith(zaliznyak$index, core), ]
    nearby <- nearby[!duplicated(nearby[, c("article", "index")]), ]
    counts <- head(sort(table(nearby$index), decreasing = TRUE), 5)
    if (length(counts) > 0) audit$similar[i] <- paste0(names(counts), " (", counts, ")", collapse = "; ")
  }
}

# Step 6. Check the example words of each key: is the word a headword, and does its article carry the key's index?
# Forms that are not headwords («звёзды») and parts of words split off by «|» are reported as not found.
examples <- data.frame()
for (i in seq_len(nrow(keys))) {
  words <- strsplit(keys$example[i], ", | / ")[[1]]
  words <- trimws(gsub("|", "", words, fixed = TRUE))
  for (word in words) {
    found <- which(lemma == tolower(word))
    if (length(found) == 0) {
      agrees <- "not a headword"
    } else if (audit$index[i] == "") {
      agrees <- "key has no index"
    } else {
      own.pairs <- zaliznyak[zaliznyak$article %in% found & zaliznyak$index == audit$index[i], ]
      if (audit$symbol[i] != "") own.pairs <- own.pairs[own.pairs$symbol == audit$symbol[i], ]
      agrees <- if (nrow(own.pairs) > 0) "agrees" else "does not agree"
    }
    examples <- rbind(examples, data.frame(key = keys$type[i], word = word, agrees = agrees,
                                           zaliznyak = paste(head(articles[found], 2), collapse = " | ")))
  }
}

# Step 7. Write the tables, print a summary, and delete the downloaded dictionary.
write.table(audit, "notation-audit.tsv", sep = "\t", quote = FALSE, row.names = FALSE, na = "")
write.table(examples, "notation-examples.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
# unlink("zalizniak-2010-master", recursive = TRUE)

cat(nrow(audit), "keys;", sum(audit$articles > 0, na.rm = TRUE), "found in Zaliznyak,",
    sum(audit$articles == 0, na.rm = TRUE), "not found,", sum(is.na(audit$articles)), "without an index.\n")
cat("\nNot found:\n")
missing <- audit[!is.na(audit$articles) & audit$articles == 0, ]
for (i in seq_len(nrow(missing))) cat(" ", missing$key[i], " →  similar:", missing$similar[i], "\n")
cat("\nExample words:\n")
print(table(examples$agrees))
