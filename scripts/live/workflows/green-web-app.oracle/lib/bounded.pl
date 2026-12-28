use strict;
use warnings;
use POSIX qw(WNOHANG);

my ( $limit, @command ) = @ARGV;
my %code = ( ALRM => 142, HUP => 129, INT => 130, TERM => 143 );
my $caller = getppid;
my $child;

sub process_tree {
    my @rows = map { [split] } `ps -axo pid=,ppid=,pgid=`;
    my %in   = ( $child => 1 );
    my %group = ( $child => 1 );
    my $size  = 0;
    while ( $size != keys %in ) {
        $size = keys %in;
        for my $row ( grep { $in{ $_->[1] } || $group{ $_->[2] } } @rows ) {
            $in{ $row->[0] } = 1;
            $group{ $row->[2] } = 1 if $row->[2] != getpgrp;
        }
    }
    return keys %in;
}

sub stop_tree {
    my %held;
    while ( my @new = grep { !$held{$_} } process_tree() ) {
        kill STOP => @new;
        @held{@new} = (1) x @new;
    }
    kill KILL => keys %held;
}

sub give_up {
    my ($signal) = @_;
    warn "bounded: no end after $limit s: @command\n" if $signal eq 'ALRM';
    stop_tree();
    waitpid $child, 0;
    exit $code{$signal};
}

$child = fork;
die "bounded: no new process\n" if !defined $child;
if ( !$child ) {
    setpgrp;
    exec { $command[0] } @command or POSIX::_exit(127);
}
$SIG{$_} = \&give_up for keys %code;
$SIG{CHLD} = sub { };
alarm $limit;
while ( waitpid( $child, WNOHANG ) != $child ) {
    give_up('TERM') if getppid != $caller;
    select undef, undef, undef, 0.2;
}
my $status = $?;
kill KILL => -$child;
exit( $status & 127 ? 128 + ( $status & 127 ) : $status >> 8 );
