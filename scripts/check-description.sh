#!/bin/bash
# Refuses a pull request description with an unfinished template: check-description.sh TITLE < DESCRIPTION
set -euo pipefail
export TITLE=$1
exec perl -0777 -ne '
  s/\r//g; s/<!--.*?-->//gs;
  my %part = map { /^(.+?)\n(.*)$/s ? ($1, $2) : () } split /^## /m;
  my @missing;
  for my $name ("Goal", "What changes", "Evidence") {
    my $text = $part{$name} // "";
    $text =~ s/^\|.*\n\| *---.*$//mg;
    $text =~ s/^Not checked: *$//mg;
    push @missing, "$name is empty" unless $text =~ /\w/;
  }
  if ($ENV{TITLE} =~ /^(feat|fix|perf|refactor)\b/) {
    my $chart = ($part{"How it works"} // "") =~ /^```mermaid\n(.*?)^```/ms ? $1 : "";
    push @missing, "How it works needs its own flowchart" if $chart !~ /\w/ or $chart =~ /A\[Start\] --> B\{Decision\}/;
  }
  print STDERR "$_\n" for @missing;
  exit(@missing ? 1 : 0);
'
