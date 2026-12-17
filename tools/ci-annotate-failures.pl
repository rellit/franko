#!/usr/bin/env perl
# Macht aus der Ausgabe von `cargo test` GitHub-Annotationen (höchstens 9): je Fehlschlag der
# Abschnitt „---- <test> stdout ----“, ein Panic außerhalb davon oder eine `error:`-Zeile von
# Cargo, jeweils mit den folgenden 40 Zeilen (genug für die Ausgabe eines Werkzeugs wie gpg). Aufruf: perl tools/ci-annotate-failures.pl test.log
use strict;
use warnings;

my (@blocks, $left);
$left = 0;
while (my $line = <>) {
    $line =~ s/\e\[[0-9;]*m//g;
    $line =~ s/\r//g;
    if ($line =~ /^---- .* ----$|^error(\[\w+\])?:/ || ($line =~ /panicked at/ && $left <= 0)) {
        push @blocks, '';
        $left = 40;
    }
    if ($left > 0) {
        $blocks[-1] .= $line;
        $left--;
    }
}
my $count = 0;
for my $block (@blocks) {
    last if ++$count > 9;
    $block =~ s/%/%25/g;
    $block =~ s/\n/%0A/g;
    print "::error title=Test fehlgeschlagen::$block\n";
}
print "::error title=Test fehlgeschlagen::keine Fehlerstelle in der Ausgabe gefunden\n" unless @blocks;
