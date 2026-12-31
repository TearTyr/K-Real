# sub not_me { }
use strict;
use warnings;

=pod

sub nor_me { }

=cut

my $counter = 0;

sub add { my ($a, $b) = @_; return $a + ($b // 10); }
sub half {
    my $x = shift;
    return $x / 2;
}
sub greet { my ($name) = @_; $name //= "stranger"; return "Hello, $name!"; }
sub total { my ($numbers) = @_; my $sum = 0; $sum += $_ for @$numbers; return $sum; }
sub double_all { my ($numbers) = @_; return [map { 2 * $_ } @$numbers]; }
sub describe { my ($person) = @_; return "$person->{name} is $person->{age}"; }
sub person { my ($name, $age) = @_; return { name => $name, age => $age, tags => ["a", "b"] }; }
sub nothing { return; }
sub say_it { my ($text) = @_; print "$text\n"; }
sub count { return ++$counter; }
sub fail { my ($text) = @_; die $text; }
sub crash { exit 9; }
sub echo { my ($value) = @_; return $value; }
sub join_all { return join("-", @_); }
sub numbers { return (1, 2, 3); }
1;
