# Answers what a Kravo program asks of a Perl file (see bridge/bridge.kv).
package KravoBridge;
use strict;
use warnings;
use JSON::PP ();
use B ();

open(my $asked, "<&=", 3) or die "no questions: $!";
open(my $told, ">&=", 4) or die "no answers: $!";
$told->autoflush(1);
my $json = JSON::PP->new->utf8->allow_nonref->canonical;
my $start = $json->decode(scalar(<$asked>) // "{}");
my @held;

# What JSON does not know, as something it does.
sub plain {
    my ($v) = @_;
    my $kind = ref $v;
    if ($kind eq "") {
        return $v unless defined $v;
        # A number that was only read as a text is still a number.
        my $flags = B::svref_2object(\$v)->FLAGS;
        if ($flags & (B::SVf_IOK | B::SVf_NOK) and !($flags & B::SVf_POK)) {
            die "$v cannot be sent to Kravo\n" if $v != $v or $v == 9**9**9 or $v == -9**9**9;
            return $v;
        }
        return $v;
    }
    return [map { plain($_) } @$v] if $kind eq "ARRAY";
    return { map { $_ => plain($v->{$_}) } keys %$v } if $kind eq "HASH";
    return $v if $kind eq "JSON::PP::Boolean" or $kind eq "SCALAR";
    push @held, $v;
    return { __held__ => scalar(@held), type => $kind };
}

sub back {
    my ($v) = @_;
    return [map { back($_) } @$v] if ref $v eq "ARRAY";
    if (ref $v eq "HASH") {
        return $held[$v->{__held__} - 1] if exists $v->{__held__};
        return { map { $_ => back($v->{$_}) } keys %$v };
    }
    return $v;
}

my ($loaded, $broken);
$| = 1;
binmode(STDOUT, ":encoding(UTF-8)");
while (my $line = <$asked>) {
    my $answer = eval {
        die $broken if defined $broken;
        if (!$loaded) {
            my ($folder) = $start->{path} =~ m{^(.*)/};
            unshift @INC, $folder if defined $folder;
            $0 = $start->{path};
            my $text = "package main; no strict; no warnings;\n#line 1 \"$start->{file}\"\n$start->{text}\n;1;";
            utf8::encode($text) if $text !~ /^\s*use utf8/m;
            my $good = eval $text;
            if (!$good) { $broken = $@; die $broken; }
            $loaded = 1;
        }
        my ($name, @args) = @{ $json->decode($line) };
        @args = map { back($_) } @args if index($line, '"__held__"') >= 0;
        no strict "refs";
        die "there is no function '$name'\n" unless defined &{"main::$name"};
        my @got = &{"main::$name"}(@args);
        # several results are a list
        $json->encode([@got == 0 ? undef : @got == 1 ? plain($got[0]) : plain([@got])]);
    };
    if (!defined $answer) {
        my $why = $@;
        $why = "error value: " . ref $why if ref $why;
        $why =~ s/\s+\z//;
        my $at = $start->{file};
        if ($why =~ s/ at (\Q$start->{file}\E) line (\d+)(?:, <[^>]*> \w+ \d+)?\.?(?:\n.*)?\z//s) { $at = "$1:$2"; }
        $answer = $json->encode({ err => $why, at => $at });
    }
    print $told $answer, "\n";
}
