

d <- readLines("ru_dbnary_ontolex.ttl")
empty.lines <- d == ""
d <- split(d, cumsum(empty.lines))
d <- lapply(d, function(x) x[x != ""])  # Dropping empty lines
d <- d[sapply(d, function(x) !grepl("^rus:__tr", x[1]))]  # Dropping translations -- takes 1 minute
