a <- readLines("yox-noquestion.txt")

library(stringdist)
d <- c(1, sapply(seq_along(a)[-1], function(i) {
  ii <- i - 11:1
  ii <- ii[ii > 0]
  min(stringdist(a[i], a[ii]))
}))

al <- split(a, cumsum(d >= 4))

for (i in 1:100) print(al[[i]])
