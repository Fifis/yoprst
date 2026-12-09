# Run from dictionary. The matched and remaining vectors keep the original YOX lines.
morphology <- read.delim("morphology.tsv", quote = "", comment.char = "#", colClasses = "character",
                         encoding = "UTF-8", na.strings = NULL)
endings <- setNames(trimws(morphology$regex), trimws(morphology$type))
endings <- endings[!duplicated(names(endings), fromLast = TRUE)]
dictionaries <- c("dict-yo.txt", "dict-yo-ye.txt", "dict-ye.txt",
                  "dict-proper-yo.txt", "dict-proper-yo-ye.txt", "dict-proper-ye.txt")

# Join each stem to its ending. Keep the file and line number as the name of the regex.
regexes <- character()
skipped <- character()
for (file in dictionaries) {
  lines <- readLines(file, encoding = "UTF-8")
  lines <- sub("[ \t]+#.*$", "", lines)
  stem <- trimws(sub("\t.*$", "", lines))
  label <- trimws(sub("\t.*$", "", sub("^[^\t]*(\t|$)", "", lines)))
  ending <- unname(endings[label])
  ending[label == ""] <- ""
  location <- paste0(file, ":", seq_along(lines))
  entry <- nzchar(stem) & !startsWith(stem, "#")
  skipped <- c(skipped, location[entry & is.na(ending)])
  keep <- entry & !is.na(ending)
  if (any(keep)) regexes <- c(regexes, setNames(paste0("^(?:", stem[keep], ending[keep], ")$"), location[keep]))
}

# Discard expressions that R cannot compile before batching them for the lookup.
valid <- logical(length(regexes))
for (i in seq_along(regexes)) {
  probe <- try(suppressWarnings(grepl(regexes[i], "", perl = TRUE)), silent = TRUE)
  valid[i] <- !inherits(probe, "try-error")
}
skipped <- c(skipped, names(regexes)[!valid])
regexes <- regexes[valid]

yox.question <- readLines("yox-question.txt", encoding = "UTF-8")
yox.noquestion <- readLines("yox-noquestion.txt", encoding = "UTF-8")
words <- unique(c(yox.question, yox.noquestion))
matched <- logical(length(words))

# Preserve case for proper names. The е-only dictionaries also cover erroneous ё spellings.
# Keep literal ё in the other patterns so that they check its actual position.
for (file in dictionaries) {
  print(file)
  patterns <- regexes[startsWith(names(regexes), paste0(file, ":"))]
  # Remove the outer ^(?: and )$ before combining patterns.
  bodies <- substring(patterns, 5L, nchar(patterns) - 2L)
  lookup <- if (startsWith(file, "dict-proper-")) words else tolower(words)
  if (endsWith(file, "-ye.txt") && !endsWith(file, "-yo-ye.txt")) {
    bodies <- chartr("ёЁ", "еЕ", bodies)
    lookup <- chartr("ёЁ", "еЕ", lookup)
  }

  # Each input line is a separate word. Give the batch one pair of anchors
  # and disable unnamed captures because the check only needs yes or no.
  # Group patterns with similar starts in the same batch.
  bodies <- sort(bodies, method = "radix")
  batch.ids <- (seq_along(bodies) - 1L) %/% 100L
  for (batch in split(bodies, batch.ids)) {
    pending <- which(!matched)
    if (!length(pending)) break
    cat(pending[1], " ", sep = "")
    pattern <- paste0("(?n)^(?:", paste(batch, collapse = "|"), ")$")
    matched[pending] <- grepl(pattern, lookup[pending], perl = TRUE)
  }
  cat("\n")
}

matched.words <- words[matched]
matched.question <- yox.question[yox.question %in% matched.words]
matched.noquestion <- yox.noquestion[yox.noquestion %in% matched.words]
remaining.question <- yox.question[!yox.question %in% matched.words]
remaining.noquestion <- yox.noquestion[!yox.noquestion %in% matched.words]
