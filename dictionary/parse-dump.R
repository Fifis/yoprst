# Why not Python?
# -- It breaks my heart to say this, but seems like neither Python package maintainers
# nor Python developers prioritise reproducibility and longevity of their projects.
# More often than not, Python is used for rapid prototyping, proofs of concept,
# and scripts to get one job done. Installing proper dependencies from `requirements.txt`
# even with Anaconda is a nightmare because the specified versions tend to disappear
# from the repository rapidly. The entire Python ecosystem is a Wild West with little to no
# regard to simple end users.
#
# R offers similar capabilities; many of its functions are wrappers around
# high-performance Fortran, C, and C++ code written by smart researchers and experts in
# algorithms, and does so arguably better than Python because code rot is much less
# of a problem (unless one relies on the unstable alien syntax of tidyverse). The
# most popular R IDE, RStudio, in terms of functionality and usability is light years
# ahead of any Python development environment. Package installation in a breeze.
# Everything works out of the box. Most package developers care about compatible syntax
# and issue proper warnings for deprecated functions. This is due to the fact that
# R package developers are often Ph.D.'s and professors in statistics, bioinformatics,
# economics etc. with a clear vision of the field and the needs of users, whilst
# many Python packages / projects are simply ‘borrow X, Y, and Z, from packages XX,
# YY, and ZZ, train a model, and implement the prediction function’.

rm(list = ls())

ncores <- 20

if (FALSE) {
  d <- data.table::fread("wiktionary-dump-parser/Russian-Russian-dict.txt.gz")
  
  d <- d[[1]] # Only the declensions
  d <- d[grepl("ё", d)]
  d <- gsub("\u0301|\u0300", "", d)
  d <- sort(d)
  
  d1 <- d
  d1 <- strsplit(d1, "\\|")
  d1 <- lapply(d1, function(x) x[grep("ё", x)])
  
  # Root form first, no phrases
  d2 <- sapply(d1, "[", 1)
  d2 <- strsplit(d2, " ")
  d2 <- lapply(d2, function(x) x[grep("ё", x)])
  d2 <- sapply(d2, "[", 1)
  
  d2 <- sort(unique(d2))
  # Reverse sorting
  library(stringi)
  d2 <- d2[order(stri_reverse(d2))]
  # d2[order(nchar(d2), decreasing = TRUE)]
}


#  setdiff with some unused declensions from the latter
setwd("~/Dropbox/repos/yoprst/dictionary/")
yox <- readLines("yox-noquestion.txt")
# drest <- unlist(lapply(d1, "[", -1))
# yox2 <- setdiff(yox, drest)


# Compare with existing dicts
# flist <- c("dict-always-yo.txt", "dict-always-ye.txt", "dict-yo-ye.txt", "dict-proper-always-yo.txt", "dict-proper-always-ye.txt", "dict-proper-yo-ye.txt")
flist <- c("dict-always-yo.txt", "dict-proper-always-yo.txt")
dvec <- do.call(c, lapply(flist, readLines))
dvec <- dvec[nchar(dvec) > 0]
dvec <- dvec[!grepl("^#", dvec)]
dvec <- tolower(dvec)
dl <- strsplit(dvec, "\t")
table(dfields <- sapply(dl, length))
dvec[dfields > 2]
dl <- lapply(dl, function(x) if (length(x) == 1) c(x, NA) else x)
dd <- as.data.frame(do.call(rbind, dl))
colnames(dd) <- c("root", "type")

# Any bad entries with missing tabs?
dd$root[grepl("_", dd$root)]  # Must be empty!

morph <- read.csv("morphology.txt", sep = "\t")
morph <- morph[!grepl("^#", morph[, 1]), ]
setdiff(dd$type, morph$type)  # Must be empty: the morphological dictionary must contain all used types
setdiff(morph$type, dd$type)  # Should be empty: there should not be any redundant types in the dictionary

dd$morph <- morph$regex[match(dd$type, morph$type)]
dd$morph[is.na(dd$morph)] <- "" 

regex <- paste0("\\b", dd$root, dd$morph, "\\b")  # Only entire words at first
partials <- readLines("dict-always-yo-partial.txt")
partials <- partials[!grepl("^#", partials)]
regex <- c(regex, partials)

library(parallel)
# Checking each word in each regex
match.tab <- do.call(rbind, parallel::mclapply(regex, function(x) grepl(x, yox), mc.cores = ncores))  # 15 s for 1k regex
matched.regex <- apply(match.tab, 1, any)

regex[matched.regex]  # These expressions are cleaning up the dictionary
# Later: check unused regexes
todelete <- sort(unique(yox[sort(unique(unlist(apply(match.tab, 1, which))))]))
print(todelete) # Clean up the TODO list

# stop()

# head(yox[order(nchar(yox), decreasing = TRUE)], 100)
# head(yox[order(nchar(yox))], 100)
# writeLines(setdiff(yox, unique(todelete)), "yox-noquestion.txt")

popularSeq <- function(n = 7) {
  s <- lapply(yox, function(x) {
    l <- nchar(x)
    if (l < n) return(NULL)
    sapply(1:(l-(n-1)), function(i) substr(x, i, i+(n-1)))
  })
  s <- sort(unique(unlist(s)))
  counts <- unlist(mclapply(s, function(x) sum(grepl(x, yox)), mc.cores = ncores))  # Counting each sequence occurrence
  names(counts) <- s
  sort(counts, decreasing = TRUE)
}

print(pop <- popularSeq(9)[1:40])

# a <- read.csv("~/Desktop/a.txt", sep = "\t")
# a$stem <- gsub(".+\\)\\??", "", a$verb)
# a <- a[order(stri_reverse(a$stem)), ]
# a$stem[duplicated(a$stem)]
